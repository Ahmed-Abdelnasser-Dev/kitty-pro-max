use kpm_core::{
    AdapterError, ContainerProvider, ContainerSummary, DockerTelemetry, ProcessRunner,
    SystemProcessRunner,
};

/// Container status adapter probing `docker ps -a` and degrading quietly to `DockerTelemetry::Off`.
#[derive(Debug)]
pub struct DockerCliAdapter<R: ProcessRunner = SystemProcessRunner> {
    docker_bin: String,
    runner: R,
}

impl DockerCliAdapter<SystemProcessRunner> {
    #[must_use]
    pub fn new() -> Self {
        Self::with_runner("docker", SystemProcessRunner)
    }
}

impl Default for DockerCliAdapter<SystemProcessRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: ProcessRunner> DockerCliAdapter<R> {
    #[must_use]
    pub fn with_runner(docker_bin: impl Into<String>, runner: R) -> Self {
        Self {
            docker_bin: docker_bin.into(),
            runner,
        }
    }
}

impl<R: ProcessRunner> ContainerProvider for DockerCliAdapter<R> {
    fn sample_containers(&self) -> DockerTelemetry {
        let args = vec![
            "ps".to_string(),
            "-a".to_string(),
            "--format".to_string(),
            "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Status}}".to_string(),
        ];

        let Ok(output) = self.runner.run(&self.docker_bin, &args) else {
            return DockerTelemetry::Off;
        };
        if output.status_code != Some(0) {
            return DockerTelemetry::Off;
        }

        parse_docker_ps_tsv(&output.stdout)
    }

    fn start_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.run_container_action("start", id_or_name)
    }

    fn stop_container(&self, id_or_name: &str) -> Result<(), AdapterError> {
        self.run_container_action("stop", id_or_name)
    }
}

impl<R: ProcessRunner> DockerCliAdapter<R> {
    fn run_container_action(&self, verb: &str, id_or_name: &str) -> Result<(), AdapterError> {
        let target = id_or_name.trim();
        if target.is_empty() {
            return Err(AdapterError::InvalidInput(
                "container id or name cannot be empty".into(),
            ));
        }

        let args = vec![verb.to_string(), target.to_string()];
        let output = self
            .runner
            .run(&self.docker_bin, &args)
            .map_err(|err| AdapterError::Unavailable(format!("docker unavailable: {err}")))?;

        if output.status_code != Some(0) {
            return Err(AdapterError::CommandFailed {
                command: format!("{} {verb} {target}", self.docker_bin),
                code: output.status_code,
                stderr: output.stderr.trim().to_string(),
            });
        }
        Ok(())
    }
}

fn parse_docker_ps_tsv(stdout: &str) -> DockerTelemetry {
    let mut containers = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.trim().is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(5, '\t');
        let (Some(id), Some(name), Some(image), Some(state), Some(status)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            continue;
        };
        containers.push(ContainerSummary {
            id: id.trim().to_string(),
            name: name.trim().to_string(),
            image: image.trim().to_string(),
            state: state.trim().to_string(),
            status: status.trim().to_string(),
        });
    }

    let running_count = containers
        .iter()
        .filter(|c| c.state.eq_ignore_ascii_case("running"))
        .count();

    DockerTelemetry::Running {
        running_count,
        total_count: containers.len(),
        containers,
    }
}

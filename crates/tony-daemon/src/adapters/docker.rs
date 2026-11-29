use std::sync::Arc;

use tony_core::{
    AdapterError, ContainerProvider, ContainerState, ContainerSummary, DockerTelemetry,
    ProcessRunner, SystemProcessRunner, SystemToolResolver, ToolResolver,
};

/// Container status adapter probing `docker`/`podman ps -a` and degrading quietly to `DockerTelemetry::Off`.
#[derive(Debug)]
pub struct DockerCliAdapter<R: ProcessRunner = SystemProcessRunner> {
    explicit_bin: Option<String>,
    tools: Arc<dyn ToolResolver>,
    runner: R,
}

impl DockerCliAdapter<SystemProcessRunner> {
    #[must_use]
    pub fn new() -> Self {
        Self::with_tools(Arc::new(SystemToolResolver::new()), SystemProcessRunner)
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
            explicit_bin: Some(docker_bin.into()),
            tools: Arc::new(SystemToolResolver::new()),
            runner,
        }
    }

    #[must_use]
    pub fn with_tools(tools: Arc<dyn ToolResolver>, runner: R) -> Self {
        Self {
            explicit_bin: None,
            tools,
            runner,
        }
    }

    fn resolve_container_bin(&self) -> Option<String> {
        if let Some(bin) = &self.explicit_bin {
            return Some(bin.clone());
        }
        self.tools
            .resolve_binary(&["docker", "podman"])
            .map(|p| p.display().to_string())
    }
}

impl<R: ProcessRunner> ContainerProvider for DockerCliAdapter<R> {
    fn sample_containers(&self) -> DockerTelemetry {
        let Some(bin) = self.resolve_container_bin() else {
            return DockerTelemetry::Off;
        };
        let args = vec![
            "ps".to_string(),
            "-a".to_string(),
            "--format".to_string(),
            "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Status}}".to_string(),
        ];

        let Ok(output) = self.runner.run(&bin, &args) else {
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
        let Some(bin) = self.resolve_container_bin() else {
            return Err(AdapterError::Unavailable(
                "no container runtime (docker/podman) found".into(),
            ));
        };

        let args = vec![verb.to_string(), target.to_string()];
        let output = self
            .runner
            .run(&bin, &args)
            .map_err(|err| AdapterError::Unavailable(format!("container runtime unavailable: {err}")))?;

        if output.status_code != Some(0) {
            return Err(AdapterError::CommandFailed {
                command: format!("{bin} {verb} {target}"),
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
            state: ContainerState::from_raw(state),
            status: status.trim().to_string(),
        });
    }

    let running_count = containers.iter().filter(|c| c.state.is_running()).count();

    DockerTelemetry::Running {
        running_count,
        total_count: containers.len(),
        containers,
    }
}

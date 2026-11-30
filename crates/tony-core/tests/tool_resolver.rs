#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

#[cfg(unix)]
use tempfile::TempDir;
#[cfg(unix)]
use tony_core::SystemToolResolver;
use tony_core::{FakeToolResolver, ToolResolver};

#[test]
fn fake_tool_resolver_resolves_candidates_and_env_overrides_deterministically() {
    let resolver = FakeToolResolver::new()
        .with_binary("podman", "/usr/bin/podman")
        .with_binary("claude", "/home/user/.local/bin/claude")
        .with_binary("micro", "/usr/bin/micro")
        .with_binary("kb", "/home/user/.local/bin/kb")
        .with_binary("code", "/usr/bin/code")
        .with_env("EDITOR", "code --wait");

    assert_eq!(
        resolver.resolve_binary(&["docker", "podman"]),
        Some(PathBuf::from("/usr/bin/podman"))
    );
    assert_eq!(
        resolver.resolve_binary(&["claude"]),
        Some(PathBuf::from("/home/user/.local/bin/claude"))
    );
    assert_eq!(resolver.resolve_binary(&["gemini"]), None);

    // $EDITOR set to "code --wait" splits cleanly and resolves binary path.
    assert_eq!(
        resolver.resolve_env_command("EDITOR", &["micro", "nvim"]),
        Some(vec!["/usr/bin/code".to_string(), "--wait".to_string()])
    );
    // $BROWSER unset -> falls back to candidate "kb".
    assert_eq!(
        resolver.resolve_env_command("BROWSER", &["kb"]),
        Some(vec!["/home/user/.local/bin/kb".to_string()])
    );
}

// Unix-only: relies on the executable permission bit. Windows resolution (PATHEXT) is covered in Task 5.
#[cfg(unix)]
#[test]
fn system_tool_resolver_scans_path_requires_executable_bit_and_respects_env() {
    let temp = TempDir::new().expect("tempdir");
    let bin1 = temp.path().join("bin1");
    let bin2 = temp.path().join("bin2");
    fs::create_dir_all(&bin1).expect("mkdir bin1");
    fs::create_dir_all(&bin2).expect("mkdir bin2");

    // Non-executable file named "docker" in bin1 must be skipped in favor of executable in bin2.
    let non_exec = bin1.join("docker");
    fs::write(&non_exec, "#!/bin/sh\n").expect("write non_exec");
    fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).expect("chmod 644");

    let exec_podman = bin2.join("podman");
    fs::write(&exec_podman, "#!/bin/sh\n").expect("write exec podman");
    fs::set_permissions(&exec_podman, fs::Permissions::from_mode(0o755)).expect("chmod 755");

    let exec_micro = bin1.join("micro");
    fs::write(&exec_micro, "#!/bin/sh\n").expect("write exec micro");
    fs::set_permissions(&exec_micro, fs::Permissions::from_mode(0o755)).expect("chmod 755");

    let exec_kb = bin2.join("kb");
    fs::write(&exec_kb, "#!/bin/sh\n").expect("write exec kb");
    fs::set_permissions(&exec_kb, fs::Permissions::from_mode(0o755)).expect("chmod 755");

    let resolver = SystemToolResolver::with_paths_and_env(
        vec![bin1, bin2],
        [("BROWSER".to_string(), "kb --headless".to_string())]
            .into_iter()
            .collect(),
    );

    assert_eq!(
        resolver.resolve_binary(&["docker", "podman"]),
        Some(exec_podman)
    );
    assert_eq!(
        resolver.resolve_env_command("EDITOR", &["micro", "nvim"]),
        Some(vec![exec_micro.display().to_string()])
    );
    assert_eq!(
        resolver.resolve_env_command("BROWSER", &["kb"]),
        Some(vec![
            exec_kb.display().to_string(),
            "--headless".to_string()
        ])
    );
    assert_eq!(resolver.resolve_binary(&["codex"]), None);
}

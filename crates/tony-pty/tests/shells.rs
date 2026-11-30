#![cfg(windows)]

use std::collections::HashMap;
use std::fs;

use tony_core::SystemToolResolver;
use tony_pty::detect_available_shells;

fn default_id_with(files: &[&str]) -> Option<String> {
    let dir = tempfile::tempdir().expect("tempdir");
    for f in files {
        fs::write(dir.path().join(f), b"").expect("write shim");
    }
    let mut env = HashMap::new();
    env.insert("PATHEXT".to_string(), ".EXE".to_string());
    let resolver = SystemToolResolver::with_paths_and_env(vec![dir.path().to_path_buf()], env);
    let shells = detect_available_shells(&resolver);
    let defaults: Vec<_> = shells.iter().filter(|s| s.is_default).collect();
    assert!(defaults.len() <= 1, "more than one default: {defaults:?}");
    defaults.first().map(|s| s.id.clone())
}

#[test]
fn windows_defaults_to_pwsh_when_present() {
    let id = default_id_with(&["pwsh.exe", "powershell.exe", "cmd.exe", "bash.exe"]);
    assert_eq!(id.as_deref(), Some("pwsh"));
}

#[test]
fn windows_falls_back_to_windows_powershell() {
    let id = default_id_with(&["powershell.exe", "cmd.exe", "bash.exe"]);
    assert_eq!(id.as_deref(), Some("powershell"));
}

#[test]
fn windows_never_defaults_to_git_bash() {
    let id = default_id_with(&["bash.exe", "cmd.exe"]);
    assert_eq!(id.as_deref(), Some("cmd"));
}

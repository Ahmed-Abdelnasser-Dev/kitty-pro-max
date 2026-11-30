use tony_core::process::background_command;

#[test]
fn background_command_runs_and_captures_stdout() {
    #[cfg(unix)]
    let mut cmd = {
        let mut c = background_command("sh");
        c.args(["-c", "echo ok"]);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = background_command("cmd");
        c.args(["/C", "echo ok"]);
        c
    };
    let output = cmd.output().expect("command should run");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ok");
}

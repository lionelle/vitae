//! Smoke tests for the `vitae` binary: parse, run, exit code, stdout/stderr.

use std::process::{Command, Output};

/// Runs the built `vitae` binary with `args`, with no `$VITAE_DIR` and a
/// config folder of its own (so a developer's config cannot interfere).
fn vitae(args: &[&str]) -> std::io::Result<Output> {
    command(args).output()
}

/// The command [`vitae`] runs, to add to.
fn command(args: &[&str]) -> Command {
    let home = std::env::temp_dir().join("vitae-cli-test-home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_vitae"));
    command
        .args(args)
        .env_remove("VITAE_DIR")
        .env_remove("VITAE_HOOK")
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"));
    command
}

/// A new data folder whose one hook, on every change, prints `HOOK-SAID`
/// and appends a line to `ran.log`.
fn hooked() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().to_str().unwrap();
    let out = vitae(&["--data", data, "init", "--name", "Ada Example"]).unwrap();
    assert!(out.status.success());
    let toml = "[[hooks]]\non = [\"change\"]\nrun = \"echo HOOK-SAID; echo ran >> ran.log\"\n";
    std::fs::write(dir.path().join("vitae.toml"), toml).unwrap();
    dir
}

/// The arguments that add a talk to the folder `data`.
fn add_talk(data: &str) -> [&str; 13] {
    [
        "--data",
        data,
        "add",
        "talk",
        "--no-prompt",
        "--set",
        "type=Panel",
        "--set",
        "title=T",
        "--set",
        "event=E",
        "--set",
        "date=2026",
    ]
}

#[test]
fn test_main_io_error_is_printed_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plain");
    std::fs::write(&file, "").unwrap();
    let out = vitae(&["--data", file.to_str().unwrap(), "fmt"]).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.matches("does not exist").count() + stderr.matches("os error").count() == 1,
        "{stderr}"
    );
}

#[test]
fn test_main_no_args_is_a_usage_error() {
    let out = vitae(&[]).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Usage: vitae"));
}

#[test]
fn test_main_unknown_flag_exits_usage_error() {
    let out = vitae(&["--bogus"]).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--bogus"));
}

#[test]
fn test_main_version_prints_package_version() {
    let out = vitae(&["--version"]).unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(env!("CARGO_PKG_VERSION")),
        "stdout: {stdout}"
    );
}

#[test]
fn test_main_error_goes_to_stderr_with_exit_one() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("none");
    let out = vitae(&["--data", missing.to_str().unwrap(), "list"]).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("error: 1 problem in the data folder"),
        "{stderr}"
    );
}

#[test]
fn test_main_init_then_check_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    let data = data.to_str().unwrap();
    assert!(
        vitae(&["--data", data, "init", "--name", "Ada Example"])
            .unwrap()
            .status
            .success()
    );
    let out = vitae(&["--data", data, "check"]).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[cfg(unix)]
#[test]
fn test_main_hook_output_goes_to_stderr_never_stdout() {
    let dir = hooked();
    let out = vitae(&add_talk(dir.path().to_str().unwrap())).unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "Added t-2026 to presentations.yml\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr), "HOOK-SAID\n");
}

#[cfg(unix)]
#[test]
fn test_main_hooks_do_not_fire_inside_a_hook() {
    let dir = hooked();
    let out = command(&add_talk(dir.path().to_str().unwrap()))
        .env("VITAE_HOOK", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!dir.path().join("ran.log").exists());
}

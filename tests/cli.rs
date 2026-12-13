//! Smoke tests for the `vitae` binary: parse, run, exit code, stdout/stderr.

use std::process::Output;

mod common;

/// Runs the built `vitae` binary with `args`, apart from the developer's
/// environment.
fn vitae(args: &[&str]) -> std::io::Result<Output> {
    common::vitae(args).output()
}

/// A new data folder whose one hook, on every change, prints `HOOK-SAID`
/// and appends a line to `ran.log`.
fn hooked() -> tempfile::TempDir {
    common::hooked("echo HOOK-SAID; echo ran >> ran.log")
}

/// The arguments that add a talk.
const ADD_TALK: [&str; 11] = [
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
];

#[test]
fn test_main_io_error_is_printed_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plain");
    std::fs::write(&file, "").unwrap();
    let out = common::vitae_in(&file, &["fmt"]).output().unwrap();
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
    let out = common::vitae_in(&missing, &["list"]).output().unwrap();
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
    common::succeed(&data, &["init", "--name", "Ada Example"]);
    common::succeed(&data, &["check"]);
}

#[cfg(unix)]
#[test]
fn test_main_hook_output_goes_to_stderr_never_stdout() {
    let dir = hooked();
    let out = common::succeed(dir.path(), &ADD_TALK);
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
    let out = common::vitae_in(dir.path(), &ADD_TALK)
        .env("VITAE_HOOK", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!dir.path().join("ran.log").exists());
}

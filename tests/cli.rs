//! Smoke tests for the `vitae` binary: parse, run, exit code.

use std::process::{Command, Output};

/// Runs the built `vitae` binary with `args`.
fn vitae(args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_vitae"))
        .args(args)
        .output()
}

#[test]
fn test_main_no_args_exits_success() {
    let out = vitae(&[]).unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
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

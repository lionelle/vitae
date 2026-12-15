//! Setup the integration tests share: the `vitae` binary, run apart from
//! the developer's own environment, paths in this project, and new data
//! folders for made-up people.
//!
//! Each test file that declares `mod common` compiles its own copy and uses
//! only part of it, so what one file leaves unused is not dead code. An
//! `#[expect(dead_code)]` would go unfulfilled, itself a warning, in any
//! file that came to use every helper.
#![allow(
    dead_code,
    reason = "each test file uses only part of the shared setup"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `rel`, inside this project (such as `samples/academic`).
pub(crate) fn project(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// The `vitae` binary with `args`, kept apart from the developer's
/// environment: no `$VITAE_DIR` or `$VITAE_HOOK`, and config and data
/// folders of its own, so their settings cannot change what a test sees.
pub(crate) fn vitae(args: &[&str]) -> Command {
    let home = std::env::temp_dir().join("vitae-test-home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_vitae"));
    command
        .args(args)
        .env_remove("VITAE_DIR")
        .env_remove("VITAE_HOOK")
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"));
    command
}

/// `vitae --data <data> args…`, as [`vitae`] runs it.
pub(crate) fn vitae_in(data: &Path, args: &[&str]) -> Command {
    let mut command = vitae(&[]);
    command.arg("--data").arg(data).args(args);
    command
}

/// Runs `vitae --data <data> args…`, failing the test unless it succeeds.
pub(crate) fn succeed(data: &Path, args: &[&str]) -> Output {
    let out = vitae_in(data, args).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "vitae {args:?}: {stderr}");
    out
}

/// A new data folder made by `vitae init --name "Ada Example"`.
pub(crate) fn new_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    succeed(dir.path(), &["init", "--name", "Ada Example"]);
    dir
}

/// A copy of `samples/<name>`, without what vitae writes there itself
/// (`out/`, `.schema/`, the lock), so a test may change it or build in it.
pub(crate) fn sample(name: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(&project(&format!("samples/{name}")), dir.path());
    dir
}

/// Copies the data files of `from` into `to`, recursively.
fn copy(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if name == "out" || name == ".schema" || name == ".vitae.lock" {
            continue;
        }
        let target = to.join(name);
        if path.is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// A [`new_folder`] whose one hook runs `script` after every change.
/// `script` goes in a TOML literal string, so it cannot hold a `'`.
pub(crate) fn hooked(script: &str) -> tempfile::TempDir {
    assert!(!script.contains('\''), "{script}");
    let dir = new_folder();
    let toml = format!("[[hooks]]\non = [\"change\"]\nrun = '{script}'\n");
    std::fs::write(dir.path().join("vitae.toml"), toml).unwrap();
    dir
}

//! Setup the integration tests share: the `vitae` binary, run apart from
//! the developer's own environment, paths in this project, and new data
//! folders for made-up people.
//!
//! Every file in `tests/` compiles this module and uses only part of it, so
//! what one file leaves unused is not dead code. `#[expect]` cannot say
//! that: in the files that do use an item the expectation would go
//! unfulfilled, which is itself a warning.
#![allow(
    dead_code,
    reason = "each test file uses only part of the shared setup"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `rel`, inside this project (`samples/academic`).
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

//! The `vitae` binary: parse arguments, run, report errors.

use std::process::ExitCode;

use clap::Parser;
use vitae::cli::{self, Cli};

/// Parses the command line and runs it, printing any error to stderr.
fn main() -> ExitCode {
    let args = Cli::parse();
    let mut stdout = std::io::stdout().lock();
    match cli::run(&args, &mut stdout) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            exit_code(&err)
        }
    }
}

/// 3 when an external program or service failed, else 1. (Usage errors exit
/// with 2 from clap before `run` is called.)
fn exit_code(err: &anyhow::Error) -> ExitCode {
    match err.downcast_ref::<vitae::error::Error>() {
        Some(vitae::error::Error::External { .. }) => ExitCode::from(3),
        _ => ExitCode::FAILURE,
    }
}

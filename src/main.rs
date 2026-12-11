//! The `vitae` binary: parse arguments, run, report errors.

use std::process::ExitCode;

use clap::Parser;
use vitae::cli::{self, Cli};

/// Parses the command line and runs it, printing any error to stderr.
fn main() -> ExitCode {
    let args = Cli::parse();
    match cli::run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

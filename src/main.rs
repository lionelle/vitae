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
            ExitCode::FAILURE
        }
    }
}

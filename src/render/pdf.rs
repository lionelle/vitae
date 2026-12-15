//! The PDF renderer's last step: TeX built with `latexmk -xelatex` in a
//! temporary folder, shell escape off, within a time limit (`process.rs`),
//! and LaTeX's errors picked out of its log when it fails.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::process::{self, Status};

/// The LaTeX log lines kept in an error message.
const LOG_LINES: usize = 12;

/// How long latexmk may take: a CV builds in seconds, and a template caught
/// in a loop must not hang a render (one over MCP would never return).
/// latexmk runs in a process group of its own so all of it can be stopped;
/// so Ctrl-C at the terminal stops vitae, and latexmk finishes on its own.
const LIMIT: Duration = Duration::from_secs(300);

/// Builds `tex` with `program` (latexmk) in a temporary folder and returns
/// the PDF, dated `epoch` (seconds since 1970) when given, so the same TeX
/// makes the same file (`XeTeX` otherwise stamps the time it ran).
///
/// # Errors
///
/// [`Error::External`] when `program` is missing, LaTeX fails (with the
/// log's error lines), or it runs past [`LIMIT`] and is stopped.
pub(super) fn build(program: &str, tex: &str, epoch: Option<u64>) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().map_err(|err| Error::io(Path::new("temporary folder"), err))?;
    let source = dir.path().join("cv.tex");
    std::fs::write(&source, tex).map_err(|err| Error::io(&source, err))?;
    let run = process::run(latexmk(program, dir.path(), epoch), LIMIT)
        .map_err(|err| Error::external(program, not_installed(&err)))?;
    let pdf = dir.path().join("cv.pdf");
    match run.status {
        Status::Exited { code: 0 } if pdf.exists() => {
            std::fs::read(&pdf).map_err(|err| Error::io(&pdf, err))
        }
        Status::Failed { message } => Err(Error::external(program, message)),
        Status::TimedOut { seconds } => Err(Error::external(
            program,
            format!("stopped after {seconds} seconds"),
        )),
        _ => {
            let log = std::fs::read_to_string(dir.path().join("cv.log")).unwrap_or_default();
            Err(Error::external(program, latex_errors(&log, &run.stderr)))
        }
    }
}

/// `program` (latexmk) building `cv.tex` in `dir` to a PDF, never stopping
/// to ask, with shell escape off, dated `epoch` when given.
fn latexmk(program: &str, dir: &Path, epoch: Option<u64>) -> Command {
    let mut command = Command::new(program);
    command
        .args([
            "-xelatex",
            // A CV never needs to run programs; nothing in one may.
            "-no-shell-escape",
            "-interaction=nonstopmode",
            "-halt-on-error",
            "-file-line-error",
            "-quiet",
            "cv.tex",
        ])
        .current_dir(dir);
    if let Some(epoch) = epoch {
        command
            .env("SOURCE_DATE_EPOCH", epoch.to_string())
            .env("FORCE_SOURCE_DATE", "1");
    }
    command
}

/// What to say when `program` could not be started.
fn not_installed(err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        "is not installed or not on PATH (`vitae check` lists what is missing)".to_owned()
    } else {
        err.to_string()
    }
}

/// The error lines of a LaTeX log; else its last lines; else latexmk's own
/// error output.
fn latex_errors(log: &str, stderr: &str) -> String {
    let marked: Vec<&str> = log
        .lines()
        .filter(|line| is_error_line(line))
        .take(LOG_LINES)
        .collect();
    if !marked.is_empty() {
        return marked.join("\n");
    }
    let source = if log.trim().is_empty() { stderr } else { log };
    let lines: Vec<&str> = source.lines().collect();
    let tail = lines
        .get(lines.len().saturating_sub(LOG_LINES)..)
        .unwrap_or_default();
    if tail.is_empty() {
        "no log was written".to_owned()
    } else {
        tail.join("\n")
    }
}

/// Whether a LaTeX log line reports an error: `! …`, or, with
/// `-file-line-error`, `file.ext:LINE: …` in any file (a package's too).
fn is_error_line(line: &str) -> bool {
    if line.starts_with('!') {
        return true;
    }
    let mut parts = line.splitn(3, ':');
    let (Some(file), Some(number), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    file.contains('.') && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests;

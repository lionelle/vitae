//! The PDF renderer's last step: TeX built with `latexmk -xelatex` in a
//! temporary folder, shell escape off, and LaTeX's errors picked out of its
//! log when it fails.

use std::path::Path;
use std::process::Command;

use crate::error::{Error, Result};

/// The LaTeX log lines kept in an error message.
const LOG_LINES: usize = 12;

/// Builds `tex` with `program` (latexmk) in a temporary folder and returns
/// the PDF.
///
/// # Errors
///
/// [`Error::External`] when `program` is missing or LaTeX fails, with the
/// log's error lines.
pub(super) fn build(program: &str, tex: &str) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir().map_err(|err| Error::io(Path::new("temporary folder"), err))?;
    let source = dir.path().join("cv.tex");
    std::fs::write(&source, tex).map_err(|err| Error::io(&source, err))?;
    let output = Command::new(program)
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
        .current_dir(dir.path())
        .output()
        .map_err(|err| external(program, &not_installed(&err)))?;
    let pdf = dir.path().join("cv.pdf");
    if !output.status.success() || !pdf.exists() {
        let log = std::fs::read_to_string(dir.path().join("cv.log")).unwrap_or_default();
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(external(program, &latex_errors(&log, &stderr)));
    }
    std::fs::read(&pdf).map_err(|err| Error::io(&pdf, err))
}

/// An [`Error::External`] for `program`.
fn external(program: &str, message: &str) -> Error {
    Error::External {
        tool: program.to_owned(),
        message: message.to_owned(),
    }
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

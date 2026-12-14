//! Programs vitae starts and waits for (hooks, latexmk). Each runs in a
//! process group of its own, with no stdin, its output going to unnamed
//! temporary files: unlike pipes, nothing waits on them when the program
//! leaves something running in the background, and they never touch
//! stdout, which `vitae mcp` speaks JSON-RPC on. A program still running
//! after its time limit is stopped together with whatever it started.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

/// How often a running program is checked on.
const POLL: Duration = Duration::from_millis(20);

/// The most of a program's output, per stream, that is read back: enough
/// for any message, and vitae's memory stays small however much a program
/// prints (the temporary file itself grows until the time limit).
const READ_LIMIT: u64 = 1 << 20;

/// How a program's run ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "result")]
pub enum Status {
    /// It exited with this code.
    Exited {
        /// The exit code; 0 is success.
        code: i32,
    },
    /// A signal ended it.
    Killed,
    /// It ran past its time limit and was stopped.
    TimedOut {
        /// The limit, in seconds.
        seconds: u64,
    },
    /// It could not be started or waited for.
    Failed {
        /// Why.
        message: String,
    },
}

/// A finished run: how it ended, and what it printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    /// How it ended.
    pub status: Status,
    /// What it printed to stdout (at most [`READ_LIMIT`] bytes).
    pub stdout: String,
    /// What it printed to stderr (at most [`READ_LIMIT`] bytes).
    pub stderr: String,
}

/// Runs `command` (stdin, stdout and stderr are set here) and waits for it,
/// up to `limit`.
///
/// # Errors
///
/// When it cannot be started; how it ended is in [`Run::status`].
pub(crate) fn run(mut command: Command, limit: Duration) -> std::io::Result<Run> {
    let (mut stdout, mut stderr) = (tempfile::tempfile()?, tempfile::tempfile()?);
    command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn()?;
    let status = wait(&mut child, limit);
    let stdout = read_back(&mut stdout);
    Ok(Run {
        status,
        stdout,
        stderr: read_back(&mut stderr),
    })
}

/// Waits up to `limit` for `child`, and stops it (with anything it
/// started) when time runs out.
fn wait(child: &mut Child, limit: Duration) -> Status {
    let deadline = Instant::now().checked_add(limit);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return ended(status),
            Ok(None) if deadline.is_some_and(|d| Instant::now() >= d) => {
                stop(child);
                let seconds = limit.as_secs();
                return Status::TimedOut { seconds };
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(err) => {
                stop(child);
                let message = format!("could not wait for it: {err}");
                return Status::Failed { message };
            }
        }
    }
}

/// What a program wrote to `file`, from the start, up to [`READ_LIMIT`].
fn read_back(file: &mut File) -> String {
    let mut bytes = Vec::new();
    let read = file
        .seek(SeekFrom::Start(0))
        .and_then(|_| file.take(READ_LIMIT).read_to_end(&mut bytes));
    if read.is_err() {
        bytes.clear();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A [`Status`], from the `exit` status a program ended with.
fn ended(exit: ExitStatus) -> Status {
    exit.code()
        .map_or(Status::Killed, |code| Status::Exited { code })
}

/// Kills `child` and, on Unix, the process group it leads (anything it
/// started), then reaps it. The `kill` program gets no stdin or stdout,
/// which may be `vitae mcp`'s JSON-RPC stream.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        let group = format!("-{}", child.id());
        let _ = Command::new("kill")
            .args(["-s", "KILL", "--", &group])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests;

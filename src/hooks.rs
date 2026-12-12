//! Hooks: shell commands from `vitae.toml` that run after a change, a
//! render or an export, so that, say, a website rebuilds itself. Each runs
//! in the data folder with the event in its environment (`VITAE_EVENT`,
//! `VITAE_SECTION`, `VITAE_ID`, `VITAE_DIR`, and `VITAE_FILE` for a render
//! or an export), within its time limit, its output captured. A hook that
//! fails is reported and the change it followed stays. Hooks never fire
//! inside a hook, so a hook that runs `vitae` cannot loop.

use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

pub use crate::config::{DIR_VAR, Hook, HookEvent};
use crate::edit::Changed;
use crate::error::Result;
use crate::store::Store;

/// Set in a hook's environment; no hooks fire while it is set.
pub const NESTED: &str = "VITAE_HOOK";

/// The event's name (`change`, `render`, `export`).
pub const EVENT_VAR: &str = "VITAE_EVENT";

/// The section changed; empty when several were, or none.
pub const SECTION_VAR: &str = "VITAE_SECTION";

/// The entries changed, by id, comma-separated.
pub const ID_VAR: &str = "VITAE_ID";

/// The file a render or an export wrote. (`VITAE_DIR`, the data folder, is
/// [`DIR_VAR`]: the variable vitae itself reads, so a `vitae` command in a
/// hook works on the same folder.)
pub const FILE_VAR: &str = "VITAE_FILE";

/// How often a running hook is checked on.
const POLL: Duration = Duration::from_millis(20);

/// What happened, as hooks see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Which event.
    pub kind: HookEvent,
    /// The section changed; empty when several were, or none.
    pub section: String,
    /// The entries changed, by id.
    pub ids: Vec<String>,
    /// The file a render or an export wrote.
    pub file: Option<PathBuf>,
}

impl Event {
    /// An event of `kind` with nothing more to say.
    #[must_use]
    pub fn new(kind: HookEvent) -> Self {
        Self {
            kind,
            section: String::new(),
            ids: Vec::new(),
            file: None,
        }
    }

    /// The change `changed` describes.
    #[must_use]
    pub fn change(changed: &Changed) -> Self {
        Self {
            section: changed.section.clone(),
            ids: changed.ids.clone(),
            ..Self::new(HookEvent::Change)
        }
    }

    /// An event of `kind` that wrote `file` (made absolute, as hooks run in
    /// the data folder).
    #[must_use]
    pub fn wrote(kind: HookEvent, file: &Path) -> Self {
        Self {
            file: Some(absolute(file)),
            ..Self::new(kind)
        }
    }
}

/// How a hook's run ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "result")]
pub enum Outcome {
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

/// One hook's run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ran {
    /// The command.
    pub command: String,
    /// How it ended.
    #[serde(flatten)]
    pub outcome: Outcome,
    /// What it printed to stdout.
    pub stdout: String,
    /// What it printed to stderr.
    pub stderr: String,
}

impl Ran {
    /// Whether it exited with code 0.
    #[must_use]
    pub fn succeeded(&self) -> bool {
        self.outcome == Outcome::Exited { code: 0 }
    }
}

impl fmt::Display for Ran {
    /// `hook `cmd` failed: exit 1` and the like.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "hook `{}` ", self.command)?;
        match &self.outcome {
            Outcome::Exited { code: 0 } => write!(f, "ran"),
            Outcome::Exited { code } => write!(f, "failed: exit {code}"),
            Outcome::Killed => write!(f, "failed: killed by a signal"),
            Outcome::TimedOut { seconds } => write!(f, "failed: still running after {seconds} s"),
            Outcome::Failed { message } => write!(f, "failed: {message}"),
        }
    }
}

/// Whether this process runs inside a hook, where no hooks fire.
#[must_use]
pub fn inside_a_hook() -> bool {
    std::env::var_os(NESTED).is_some()
}

/// Runs the data folder's hooks for `event`, as `vitae.toml` in `store`
/// lists them, one after another, and returns each run. (Callers check
/// [`inside_a_hook`] and `--no-hooks` first.)
///
/// # Errors
///
/// When `vitae.toml` cannot be read.
pub fn fire(store: &Store, event: &Event) -> Result<Vec<Ran>> {
    Ok(run_all(&store.settings()?.hooks, store.dir(), event))
}

/// Runs the hooks among `hooks` that are on for `event`, in `dir`.
#[must_use]
pub fn run_all(hooks: &[Hook], dir: &Path, event: &Event) -> Vec<Ran> {
    let on = hooks.iter().filter(|h| h.on.contains(&event.kind));
    on.map(|hook| run(hook, dir, event)).collect()
}

/// `path` made absolute against the current folder, since a hook runs in
/// the data folder and a relative path would mean something else there.
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Runs one hook.
fn run(hook: &Hook, dir: &Path, event: &Event) -> Ran {
    let dir = absolute(dir);
    let (outcome, stdout, stderr) = match spawn(hook, &dir, event) {
        Ok(started) => finish(started, Duration::from_secs(hook.timeout)),
        Err(err) => {
            let message = format!("could not start it in {}: {err}", dir.display());
            (failed(message), String::new(), String::new())
        }
    };
    Ran {
        command: hook.run.clone(),
        outcome,
        stdout,
        stderr,
    }
}

/// A started hook, and the files its output goes to.
struct Started {
    /// The shell running the hook.
    child: Child,
    /// Its stdout.
    stdout: File,
    /// Its stderr.
    stderr: File,
}

/// Starts `hook` in `dir`, its output going to unnamed temporary files:
/// unlike pipes, nothing waits on them when a hook leaves a process
/// running in the background.
fn spawn(hook: &Hook, dir: &Path, event: &Event) -> std::io::Result<Started> {
    let (stdout, stderr) = (tempfile::tempfile()?, tempfile::tempfile()?);
    let mut command = shell(&hook.run);
    command
        .current_dir(dir)
        .envs(environment(dir, event))
        .env(NESTED, "1")
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let child = command.spawn()?;
    Ok(Started {
        child,
        stdout,
        stderr,
    })
}

/// Waits for a started hook (up to `limit`), and reads back its output.
fn finish(mut started: Started, limit: Duration) -> (Outcome, String, String) {
    let outcome = wait(&mut started.child, limit);
    let stdout = read_back(&mut started.stdout);
    (outcome, stdout, read_back(&mut started.stderr))
}

/// [`Outcome::Failed`] with `message`.
fn failed(message: String) -> Outcome {
    Outcome::Failed { message }
}

/// The shell command that runs `script`.
fn shell(script: &str) -> Command {
    #[cfg(unix)]
    let (program, flag) = ("sh", "-c");
    #[cfg(not(unix))]
    let (program, flag) = ("cmd", "/C");
    let mut command = Command::new(program);
    command.arg(flag).arg(script);
    command
}

/// The variables a hook gets for `event`.
fn environment(dir: &Path, event: &Event) -> [(&'static str, String); 5] {
    let file = event
        .file
        .as_deref()
        .map_or_default(|f| f.display().to_string());
    [
        (EVENT_VAR, event.kind.name().to_owned()),
        (SECTION_VAR, event.section.clone()),
        (ID_VAR, event.ids.join(",")),
        (DIR_VAR, dir.display().to_string()),
        (FILE_VAR, file),
    ]
}

/// Waits up to `limit` for `child`, and stops it (with anything it
/// started) when time runs out.
fn wait(child: &mut Child, limit: Duration) -> Outcome {
    let deadline = Instant::now().checked_add(limit);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return ended(status),
            Ok(None) if deadline.is_some_and(|d| Instant::now() >= d) => {
                stop(child);
                let seconds = limit.as_secs();
                return Outcome::TimedOut { seconds };
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(err) => {
                stop(child);
                return failed(format!("could not wait for it: {err}"));
            }
        }
    }
}

/// What a hook wrote to `file`, from the start.
fn read_back(file: &mut File) -> String {
    let mut bytes = Vec::new();
    let read = file
        .seek(SeekFrom::Start(0))
        .and_then(|_| file.read_to_end(&mut bytes));
    if read.is_err() {
        bytes.clear();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The outcome for a hook that ended with `status`.
fn ended(status: ExitStatus) -> Outcome {
    status
        .code()
        .map_or(Outcome::Killed, |code| Outcome::Exited { code })
}

/// Kills `child` and, on Unix, the process group it leads (anything the
/// shell started), then reaps it. The `kill` program gets no stdin or
/// stdout, which may be `vitae mcp`'s JSON-RPC stream.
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

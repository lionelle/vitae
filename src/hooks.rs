//! Hooks: shell commands from `vitae.toml` that run after a change, a
//! render or an export, so that, say, a website rebuilds itself. Each runs
//! in the data folder with the event in its environment (`VITAE_EVENT`,
//! `VITAE_SECTION`, `VITAE_ID`, `VITAE_DIR`, and `VITAE_FILE` for a render
//! or an export), within its time limit, its output captured. A hook that
//! fails is reported and the change it followed stays. Hooks never fire
//! inside a hook, so a hook that runs `vitae` cannot loop.

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;

pub use crate::config::{Hook, HookEvent};
use crate::edit::Changed;
use crate::store::Store;

/// Set in a hook's environment; no hooks fire while it is set.
pub const NESTED: &str = "VITAE_HOOK";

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

    /// An event of `kind` that wrote `file`.
    #[must_use]
    pub fn wrote(kind: HookEvent, file: &Path) -> Self {
        Self {
            file: Some(file.to_path_buf()),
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

/// Runs the data folder's hooks for `event` (as `vitae.toml` in `store`
/// lists them), one after another. Returns each run; none inside a hook.
#[must_use]
pub fn fire(store: &Store, event: &Event) -> Vec<Ran> {
    if std::env::var_os(NESTED).is_some() {
        return Vec::new();
    }
    run_all(&store.settings().hooks, store.dir(), event)
}

/// Runs the hooks among `hooks` that are on for `event`, in `dir`.
#[must_use]
pub fn run_all(hooks: &[Hook], dir: &Path, event: &Event) -> Vec<Ran> {
    let on = hooks.iter().filter(|h| h.on.contains(&event.kind));
    on.map(|hook| run(hook, dir, event)).collect()
}

/// Runs one hook.
fn run(hook: &Hook, dir: &Path, event: &Event) -> Ran {
    let mut command = shell(&hook.run);
    command
        .current_dir(dir)
        .envs(environment(dir, event))
        .env(NESTED, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let (outcome, stdout, stderr) = match command.spawn() {
        Ok(child) => wait(child, Duration::from_secs(hook.timeout)),
        Err(err) => (
            failed(format!("could not start: {err}")),
            String::new(),
            String::new(),
        ),
    };
    Ran {
        command: hook.run.clone(),
        outcome,
        stdout,
        stderr,
    }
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
        ("VITAE_EVENT", event.kind.name().to_owned()),
        ("VITAE_SECTION", event.section.clone()),
        ("VITAE_ID", event.ids.join(",")),
        ("VITAE_DIR", dir.display().to_string()),
        ("VITAE_FILE", file),
    ]
}

/// Waits up to `limit` for `child`, reading its output meanwhile, and stops
/// it (with anything it started) when time runs out.
fn wait(mut child: Child, limit: Duration) -> (Outcome, String, String) {
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());
    let deadline = Instant::now() + limit;
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => break ended(status),
            Ok(None) if Instant::now() >= deadline => {
                stop(&mut child);
                break Outcome::TimedOut {
                    seconds: limit.as_secs(),
                };
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(err) => {
                stop(&mut child);
                break failed(format!("could not wait for it: {err}"));
            }
        }
    };
    (outcome, joined(stdout), joined(stderr))
}

/// Reads `pipe` to its end on a thread of its own, so a hook that prints a
/// lot cannot block on a full pipe.
fn read_all<R: Read + Send + 'static>(pipe: Option<R>) -> Option<JoinHandle<String>> {
    pipe.map(|mut pipe| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    })
}

/// What a reader thread read.
fn joined(reader: Option<JoinHandle<String>>) -> String {
    reader.and_then(|r| r.join().ok()).unwrap_or_default()
}

/// The outcome for a hook that ended with `status`.
fn ended(status: ExitStatus) -> Outcome {
    status
        .code()
        .map_or(Outcome::Killed, |code| Outcome::Exited { code })
}

/// Kills `child` and, on Unix, the process group it leads (anything the
/// shell started), then reaps it.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        let group = format!("-{}", child.id());
        let _ = Command::new("kill")
            .args(["-s", "KILL", "--", &group])
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests;

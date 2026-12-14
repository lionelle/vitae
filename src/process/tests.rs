//! Tests for running a program within a time limit.

use super::*;

/// `script` run by `sh`.
#[cfg(unix)]
fn sh(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

#[cfg(unix)]
#[test]
fn test_run_reports_the_exit_and_the_output() {
    let run = run(
        sh("echo out; echo err >&2; exit 3"),
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(run.status, Status::Exited { code: 3 });
    assert_eq!(
        (run.stdout.as_str(), run.stderr.as_str()),
        ("out\n", "err\n")
    );
}

#[cfg(unix)]
#[test]
fn test_run_stops_a_program_past_its_limit() {
    let run = run(sh("sleep 30"), Duration::from_millis(200)).unwrap();
    assert_eq!(run.status, Status::TimedOut { seconds: 0 });
}

#[cfg(unix)]
#[test]
fn test_run_reads_back_at_most_the_cap() {
    let run = run(sh("head -c 3000000 /dev/zero"), Duration::from_secs(30)).unwrap();
    assert_eq!(run.stdout.len(), usize::try_from(READ_LIMIT).unwrap());
}

#[test]
fn test_run_a_missing_program_is_an_error() {
    let missing = Command::new("vitae-no-such-program");
    assert!(run(missing, Duration::from_secs(1)).is_err());
}

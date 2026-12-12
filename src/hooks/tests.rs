use super::*;

/// A hook on `on` running `run`, stopped after `timeout` seconds.
fn hook(on: &[HookEvent], run: &str, timeout: u64) -> Hook {
    Hook {
        on: on.to_vec(),
        run: run.into(),
        timeout,
    }
}

/// A change to two talks.
fn change() -> Event {
    Event {
        section: "presentations".into(),
        ids: vec!["a".into(), "b".into()],
        ..Event::new(HookEvent::Change)
    }
}

#[cfg(unix)]
#[test]
fn test_run_all_passes_the_event_in_the_environment() {
    let dir = tempfile::tempdir().unwrap();
    let echo = r#"printf '%s|%s|%s|%s|%s|%s' "$VITAE_EVENT" "$VITAE_SECTION" "$VITAE_ID" "$VITAE_DIR" "$VITAE_FILE" "$VITAE_HOOK""#;
    let ran = run_all(
        &[hook(&[HookEvent::Change], echo, 10)],
        dir.path(),
        &change(),
    );
    let expected = format!("change|presentations|a,b|{}||1", dir.path().display());
    assert_eq!(ran[0].stdout, expected);
    assert!(ran[0].succeeded());
    let file = Event::wrote(HookEvent::Export, Path::new("/tmp/site.json"));
    let ran = run_all(
        &[hook(&[HookEvent::Export], "printf %s \"$VITAE_FILE\"", 10)],
        dir.path(),
        &file,
    );
    assert_eq!(ran[0].stdout, "/tmp/site.json");
}

#[cfg(unix)]
#[test]
fn test_run_all_runs_in_the_folder_and_only_for_its_events() {
    let dir = tempfile::tempdir().unwrap();
    let hooks = [
        hook(&[HookEvent::Change], "echo changed >> log", 10),
        hook(
            &[HookEvent::Render, HookEvent::Export],
            "echo built >> log",
            10,
        ),
    ];
    assert_eq!(run_all(&hooks, dir.path(), &change()).len(), 1);
    assert_eq!(
        run_all(&hooks, dir.path(), &Event::new(HookEvent::Export)).len(),
        1
    );
    let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
    assert_eq!(log, "changed\nbuilt\n");
}

#[cfg(unix)]
#[test]
fn test_run_all_reports_failures_and_keeps_going() {
    let dir = tempfile::tempdir().unwrap();
    let hooks = [
        hook(&[HookEvent::Change], "echo oops >&2; exit 3", 10),
        hook(&[HookEvent::Change], "kill -9 $$", 10),
        hook(&[HookEvent::Change], "echo after", 10),
    ];
    let ran = run_all(&hooks, dir.path(), &change());
    assert_eq!(ran[0].outcome, Outcome::Exited { code: 3 });
    assert_eq!(ran[0].stderr, "oops\n");
    assert_eq!(
        ran[0].to_string(),
        "hook `echo oops >&2; exit 3` failed: exit 3"
    );
    assert_eq!(ran[1].outcome, Outcome::Killed);
    assert_eq!(ran[2].stdout, "after\n");
}

#[cfg(unix)]
#[test]
fn test_run_all_stops_a_hook_past_its_limit_with_what_it_started() {
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let slow = hook(&[HookEvent::Change], "sleep 30 && echo late", 0);
    let ran = run_all(&[slow], dir.path(), &change());
    assert_eq!(ran[0].outcome, Outcome::TimedOut { seconds: 0 });
    assert_eq!(ran[0].stdout, "");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

#[cfg(unix)]
#[test]
fn test_run_all_reads_large_output_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let loud = hook(
        &[HookEvent::Change],
        "head -c 300000 /dev/zero | tr '\\0' x",
        20,
    );
    let ran = run_all(&[loud], dir.path(), &change());
    assert_eq!(ran[0].stdout.len(), 300_000);
}

#[test]
fn test_display_of_every_outcome() {
    let ran = |outcome| Ran {
        command: "x".into(),
        outcome,
        stdout: String::new(),
        stderr: String::new(),
    };
    let cases = [
        (Outcome::Exited { code: 0 }, "hook `x` ran"),
        (Outcome::Killed, "hook `x` failed: killed by a signal"),
        (
            Outcome::TimedOut { seconds: 5 },
            "hook `x` failed: still running after 5 s",
        ),
        (
            Outcome::Failed {
                message: "no sh".into(),
            },
            "hook `x` failed: no sh",
        ),
    ];
    for (outcome, text) in cases {
        assert_eq!(ran(outcome).to_string(), text);
    }
}

#[test]
fn test_event_constructors_and_serialised_outcome() {
    let changed = Changed {
        section: "talks".into(),
        ids: vec!["t".into()],
        files: vec![],
    };
    let event = Event::change(&changed);
    assert_eq!(
        (event.kind, event.section.as_str(), event.file),
        (HookEvent::Change, "talks", None)
    );
    let json = serde_json::to_value(Ran {
        command: "x".into(),
        outcome: Outcome::Exited { code: 2 },
        stdout: "o".into(),
        stderr: String::new(),
    })
    .unwrap();
    assert_eq!(
        json,
        serde_json::json!({"command": "x", "result": "exited", "code": 2, "stdout": "o", "stderr": ""})
    );
}

#[test]
fn test_fire_reads_hooks_from_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    assert_eq!(fire(&store, &change()), []);
    let toml = "[[hooks]]\non = [\"change\"]\nrun = \"echo hi\"\n";
    std::fs::write(store.path("vitae.toml"), toml).unwrap();
    let ran = fire(&store, &change());
    assert_eq!(ran.len(), 1);
    assert!(ran[0].succeeded(), "{ran:?}");
}

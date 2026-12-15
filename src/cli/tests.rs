//! Tests for argument parsing and each command's output.

use std::path::PathBuf;

use super::*;
use crate::date::{Date, this_year};
use crate::fetch::recorded::Recorded;
use crate::model::custom::{Form, Layout};
use crate::prompt::script::Script;
use clap::CommandFactory;
use clap::Parser;

/// Parses `args` after `vitae`.
fn parse(args: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("vitae").chain(args.iter().copied())).unwrap()
}

/// Runs `vitae --data <dir> args…` with `http` for the web and `ask` for
/// questions; returns the exit code, the output and the log (hooks'
/// output and warnings), or the error.
fn vitae_logged<'a>(
    dir: &std::path::Path,
    args: &[&str],
    http: &'a dyn Http,
    ask: Option<&'a mut dyn Ask>,
) -> anyhow::Result<(ExitCode, String, String)> {
    let data = dir.to_string_lossy().into_owned();
    let mut full = vec!["--data", data.as_str()];
    full.extend_from_slice(args);
    let (mut out, mut log) = (Vec::new(), Vec::new());
    let context = Context {
        http,
        ask,
        log: &mut log,
        in_hook: false,
    };
    let code = run_with(&parse(&full), &mut out, context)?;
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    Ok((code, text(out), text(log)))
}

/// [`vitae_logged`] without the log.
fn vitae_with<'a>(
    dir: &std::path::Path,
    args: &[&str],
    http: &'a dyn Http,
    ask: Option<&'a mut dyn Ask>,
) -> anyhow::Result<(ExitCode, String)> {
    vitae_logged(dir, args, http, ask).map(|(code, out, _)| (code, out))
}

/// Runs `vitae --data <dir> args…` with no one to ask and no network, and
/// returns the exit code and output.
fn vitae(dir: &std::path::Path, args: &[&str]) -> (ExitCode, String) {
    vitae_with(dir, args, &Recorded::default(), None).unwrap()
}

/// Like [`vitae`], for a command expected to fail; returns the error text.
fn vitae_err(dir: &std::path::Path, args: &[&str]) -> String {
    let err = vitae_with(dir, args, &Recorded::default(), None).unwrap_err();
    err.to_string()
}

/// The entry count `vitae list` prints for `section`.
fn count(out: &str, section: &str) -> Option<usize> {
    let line = out
        .lines()
        .find(|line| line.split_whitespace().next() == Some(section))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// A data folder imported from the made-up website fixture.
fn imported() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let fixture = crate::testing::website();
    let (code, out) = vitae(dir.path(), &["init", "--from", fixture.to_str().unwrap()]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(count(&out, "publications"), Some(5), "{out}");
    dir
}

#[test]
fn test_cli_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn test_cli_global_flags_work_after_subcommand() {
    let cli = parse(&["check", "--data", "/tmp/cv", "--no-hooks"]);
    assert_eq!(cli.data, Some(PathBuf::from("/tmp/cv")));
    assert!(cli.no_hooks);
    assert!(matches!(cli.command, Command::Check));
}

#[test]
fn test_cli_requires_a_command_and_parses_query_alias() {
    assert!(Cli::try_parse_from(["vitae"]).is_err());
    let cli = parse(&["query", "talks", "--since", "2020", "--text", "x", "--json"]);
    let Command::List(args) = cli.command else {
        panic!("not list")
    };
    assert_eq!(
        (args.period.from, args.text.as_deref(), args.json),
        (Some(Date::Year(2020)), Some("x"), true)
    );
}

#[test]
fn test_cli_period_takes_a_year_or_a_range() {
    let period = |args: &[&str]| {
        let mut full = vec!["list"];
        full.extend_from_slice(args);
        let Command::List(list) = parse(&full).command else {
            panic!("not list")
        };
        list.period
    };
    assert_eq!(period(&["--year", "2006"]).year, Some(2006));
    let range = period(&["--from", "2025-07", "--to", "Fall 2026"]);
    assert_eq!(range.from, Date::parse("2025-07").ok());
    assert_eq!(range.to, Date::parse("Fall 2026").ok());
    for bad in [
        ["list", "--year", "2006", "--from", "2005"],
        ["list", "--year", "2006", "--to", "2007"],
        ["list", "--from", "2005", "--since", "2005"],
        ["list", "--from", "someday", "--to", "2007"],
    ] {
        let mut full = vec!["vitae"];
        full.extend_from_slice(&bad);
        assert!(Cli::try_parse_from(full).is_err(), "{bad:?}");
    }
}

#[test]
fn test_cli_section_new_parses_enums_and_rejects_bad_ones() {
    let cli = parse(&[
        "section",
        "new",
        "skills",
        "--title",
        "S",
        "--layout",
        "categories",
        "--forms",
        "long,short",
    ]);
    let Command::Section(SectionCommand::New { layout, forms, .. }) = cli.command else {
        panic!()
    };
    assert_eq!(layout, Layout::Categories);
    assert_eq!(forms, [Form::Long, Form::Short]);
    let bad = Cli::try_parse_from([
        "vitae", "section", "new", "s", "--title", "S", "--layout", "grid",
    ]);
    assert!(bad.is_err());
}

#[test]
fn test_list_without_a_section_filters_every_section() {
    let dir = imported();
    let (_, out) = vitae(dir.path(), &["list", "--year", "2025"]);
    let headings: Vec<&str> = out
        .lines()
        .filter(|line| line.ends_with(')') && !line.starts_with(' '))
        .filter(|line| !line.contains("  "))
        .collect();
    assert_eq!(
        headings,
        ["employment (1)", "publications (1)", "service (2)"],
        "{out}"
    );
    assert!(out.contains("(2021 – Current)"), "{out}");
    assert!(out.contains("\n\npublications ("), "{out}");
    let (_, json) = vitae(dir.path(), &["list", "--from", "2025", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(
        value
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["section"].is_string())
    );
    let (_, text) = vitae(dir.path(), &["list", "--text", "spacing"]);
    assert!(
        text.contains("publications (") && text.contains("presentations ("),
        "{text}"
    );
    let err = vitae_err(dir.path(), &["list", "--from", "2026", "--to", "2025"]);
    assert!(err.contains("starts (2026) after it ends (2025)"), "{err}");
}

#[test]
fn test_cli_schema_needs_name_or_write_not_both() {
    assert!(Cli::try_parse_from(["vitae", "schema"]).is_err());
    assert!(Cli::try_parse_from(["vitae", "schema", "profile", "--write"]).is_err());
    parse(&["schema", "--write"]);
}

/// How many render tools are missing on this machine's `PATH` (each adds a
/// warning to `vitae check`).
fn missing_tools() -> usize {
    crate::tools::missing(
        &crate::tools::RENDER_TOOLS,
        std::env::var_os("PATH").as_deref(),
    )
    .len()
}

#[test]
fn test_check_reports_ok_and_errors() {
    let dir = imported();
    let (code, out) = vitae(dir.path(), &["check"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(
        out.contains("warning: publications.bib [example2020tutoring]"),
        "{out}"
    );
    assert!(
        out.lines().last().unwrap().starts_with(&format!(
            "ok: 19 entries, {}",
            plural(1 + missing_tools(), "warning")
        )),
        "{out}"
    );
    std::fs::write(dir.path().join("grants.yml"), "items: 3\n").unwrap();
    let (code, out) = vitae(dir.path(), &["check"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.contains("grants.yml: "), "{out}");
    assert!(
        out.lines().last().unwrap().starts_with(&format!(
            "1 error, {}",
            plural(1 + missing_tools(), "warning")
        )),
        "{out}"
    );
}

#[test]
fn test_list_overview_section_and_json() {
    let dir = imported();
    let (_, out) = vitae(dir.path(), &["list"]);
    assert_eq!(count(&out, "presentations"), Some(2), "{out}");
    let (_, out) = vitae(dir.path(), &["list", "talks", "--since", "2025"]);
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(
        out.starts_with(
            "example2026spacing  2026-08-03  Invited Presentation: Spacing in Practice"
        ),
        "{out}"
    );
    let (_, out) = vitae(
        dir.path(),
        &["query", "papers", "--text", "müller", "--json"],
    );
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value[0]["id"], "example2025spacing");
    assert_eq!(value[0]["entry"]["award"], "Best Paper, SIGCSE 2025");
    let (_, out) = vitae(dir.path(), &["list", "--json"]);
    assert!(out.trim_start().starts_with('['), "{out}");
}

#[test]
fn test_list_unknown_section_is_an_error() {
    let dir = imported();
    let err = vitae_err(dir.path(), &["list", "hobbies"]);
    assert!(err.contains("no section `hobbies`"), "{err}");
}

#[test]
fn test_fmt_reports_nothing_to_change_after_init() {
    let dir = imported();
    let (_, out) = vitae(dir.path(), &["fmt"]);
    assert_eq!(out, "Nothing to change\n");
    std::fs::write(
        dir.path().join("grants.yml"),
        "items:\n- title: New\n  year: 2021\n",
    )
    .unwrap();
    let (_, out) = vitae(dir.path(), &["fmt"]);
    assert_eq!(out, "Rewrote grants.yml\n");
}

#[test]
fn test_schema_prints_and_writes() {
    let dir = imported();
    let (_, out) = vitae(dir.path(), &["schema", "employment"]);
    assert!(out.contains("\"$schema\""), "{out}");
    std::fs::remove_dir_all(dir.path().join(".schema")).unwrap();
    let (_, out) = vitae(dir.path(), &["schema", "--write"]);
    assert!(out.starts_with("Wrote "), "{out}");
    assert!(dir.path().join(".schema/section.json").exists());
    assert!(vitae_err(dir.path(), &["schema", "nope"]).contains("no schema"));
}

#[test]
fn test_section_new_then_list() {
    let dir = imported();
    let args = [
        "section",
        "new",
        "programming-skills",
        "--title",
        "Programming Skills",
        "--layout",
        "categories",
    ];
    let (_, out) = vitae(dir.path(), &args);
    assert_eq!(out, "Created sections/programming-skills.yml\n");
    let (_, out) = vitae(dir.path(), &["section", "list"]);
    assert_eq!(out, "programming-skills     0  (Programming Skills)\n");
    let err = vitae_err(
        dir.path(),
        &[
            "section", "new", "Bad Name", "--title", "X", "--layout", "list",
        ],
    );
    assert!(err.contains("not a section name"), "{err}");
}

#[test]
fn test_init_empty_folder_with_name() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("cv");
    let (_, out) = vitae(&target, &["init", "--name", "Ada Example"]);
    assert!(out.starts_with("Created "), "{out}");
    let (code, _) = vitae(&target, &["check"]);
    assert_eq!(code, ExitCode::SUCCESS);
}

#[test]
fn test_commands_on_missing_folder_fail_clearly() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("none");
    let err = vitae_err(&missing, &["list"]);
    assert!(
        err.contains("does not exist; create it with `vitae init`"),
        "{err}"
    );
    let (code, out) = vitae(&missing, &["check"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(out.contains("does not exist"), "{out}");
}

#[test]
fn test_parse_enum() {
    assert_eq!(parse_enum::<Layout>("dated"), Ok(Layout::Dated));
    assert!(
        parse_enum::<Form>("medium")
            .unwrap_err()
            .contains("unknown variant")
    );
}

#[test]
fn test_render_tex_only_prints_path_and_unknown_template_fails() {
    let dir = imported();
    let out = dir.path().join("build");
    let (code, text) = vitae(
        dir.path(),
        &[
            "render",
            "short",
            "--tex-only",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        text,
        format!("Wrote {}\n", out.join("ada-example-short.tex").display())
    );
    let err = vitae_err(dir.path(), &["render", "fancy", "--tex-only"]);
    assert!(err.contains("no template `fancy`"), "{err}");
}

/// Runs `vitae args…` split at `;` in `dir`, expecting success; returns the
/// output.
fn ok(dir: &std::path::Path, args: &str) -> String {
    let args: Vec<&str> = args.split(';').collect();
    let (code, out) = vitae(dir, &args);
    assert_eq!(code, ExitCode::SUCCESS, "{args:?}");
    out
}

#[test]
fn test_add_edit_and_end_a_position() {
    let dir = imported();
    let add = "add;position;--no-prompt;--set;title=Director;--set;org=Example Lab;\
               --set;start=2026-01;--set;bullets=[Runs the lab]";
    assert_eq!(
        ok(dir.path(), add),
        "Added director-2026 to employment.yml\n"
    );
    let edit = "edit;jobs;director-2026;--set;location=Boston;--push;bullets=Hires";
    assert_eq!(
        ok(dir.path(), edit),
        "Changed director-2026 in employment.yml\n"
    );
    let end = "end;employment;director-2026;--date;2026-06";
    assert_eq!(
        ok(dir.path(), end),
        "Ended director-2026 in employment.yml\n"
    );
    let out = ok(dir.path(), "list;employment;--json");
    let views: serde_json::Value = serde_json::from_str(&out).unwrap();
    let entry = &views[0]["entry"];
    let bullets = serde_json::json!(["Runs the lab", "Hires"]);
    assert_eq!(entry["bullets"], bullets);
    assert_eq!(entry["location"], "Boston");
    assert_eq!(entry["end"], "2026-06");
}

#[test]
fn test_add_semester_and_end_without_date_uses_this_year() {
    let dir = imported();
    let (_, list) = vitae(dir.path(), &["list", "teaching"]);
    let course = list.split_whitespace().next().unwrap().to_owned();
    let semester = [
        "add",
        "semester",
        "--no-prompt",
        "--set",
        &format!("course={course}"),
        "--set",
        "term=Fall 2030",
    ];
    let (_, out) = vitae(dir.path(), &semester);
    assert_eq!(out, format!("Added {course} to teaching.yml\n"));
    let (_, roles) = vitae(dir.path(), &["list", "service"]);
    let role = roles.split_whitespace().next().unwrap().to_owned();
    assert_eq!(
        vitae(dir.path(), &["end", "service", &role]).0,
        ExitCode::SUCCESS
    );
    let (_, out) = vitae(dir.path(), &["list", "service", "--json"]);
    let views: serde_json::Value = serde_json::from_str(&out).unwrap();
    let ended = views
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == role.as_str())
        .unwrap();
    assert_eq!(ended["entry"]["end"], this_year());
}

#[test]
fn test_add_and_edit_report_bad_input() {
    let dir = imported();
    let missing = vitae_err(
        dir.path(),
        &["add", "talk", "--no-prompt", "--set", "title=X"],
    );
    assert!(missing.contains("`eventtitle` is missing"), "{missing}");
    let semester = vitae_err(dir.path(), &["add", "semester", "--no-prompt"]);
    assert!(semester.contains("needs a `course`"), "{semester}");
    let nothing = vitae_err(dir.path(), &["edit", "talks", "x"]);
    assert!(nothing.starts_with("nothing to change"), "{nothing}");
    let unknown = vitae_err(dir.path(), &["edit", "talks", "x", "--unset", "venue"]);
    assert_eq!(unknown, "no entry with id `x` in presentations");
    let bad = Cli::try_parse_from(["vitae", "edit", "talks", "x", "--set", "novalue"]);
    assert!(bad.is_err());
    let date = Cli::try_parse_from(["vitae", "end", "service", "x", "--date", "someday"]);
    assert!(date.is_err());
}

#[test]
fn test_add_and_edit_a_paper() {
    let dir = imported();
    let add = "add;paper;--no-prompt;--set;kind=journal;--set;title=On Fixtures;\
               --set;author=[Ada Example];--set;date=2026;--set;journal=J. Tests";
    assert_eq!(
        ok(dir.path(), add),
        "Added example2026fixtures to publications.bib\n"
    );
    let edit = "edit;papers;example2026fixtures;--set;venueshort=JT;--unset;journal";
    let out = ok(dir.path(), edit);
    assert_eq!(out, "Changed example2026fixtures in publications.bib\n");
    let out = ok(dir.path(), "list;papers;--text;Fixtures;--json");
    let views: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(views[0]["entry"]["venue_short"], "JT");
    assert_eq!(views[0]["entry"]["venue"], serde_json::Value::Null);
}

/// Runs `vitae --data <dir> args…` (split at `;`) with web requests
/// answered by the recorded example author; returns the output.
fn with_web(dir: &std::path::Path, args: &str) -> String {
    let args: Vec<&str> = args.split(';').collect();
    let (code, out) = vitae_with(dir, &args, &Recorded::example_author(), None).unwrap();
    assert_eq!(code, ExitCode::SUCCESS, "{args:?}");
    out
}

#[test]
fn test_pubs_import_dry_run_then_import_then_nothing_new() {
    let dir = imported();
    let dry = with_web(dir.path(), "pubs;import;--openalex;A5000000001;--dry-run");
    assert_eq!(dry.matches("cvreview").count(), 5, "{dry}");
    let (_, list) = vitae(dir.path(), &["list"]);
    assert_eq!(count(&list, "publications"), Some(5));
    let out = with_web(dir.path(), "pubs;import;--openalex;A5000000001");
    assert!(
        out.starts_with("Added example2024testing: Testing Things at Scale, Proceedings"),
        "{out}"
    );
    assert!(
        out.ends_with("5 entries to review: remove `cvreview` from each once checked\n"),
        "{out}"
    );
    let again = with_web(dir.path(), "pubs;import;--openalex;A5000000001");
    assert_eq!(
        again,
        "Nothing new: 5 works on OpenAlex, all in publications.bib\n"
    );
    let (_, check) = vitae(dir.path(), &["check"]);
    assert_eq!(check.matches("not yet reviewed").count(), 6, "{check}");
    assert!(
        check.lines().last().unwrap().starts_with("ok: 24 entries"),
        "{check}"
    );
}

#[test]
fn test_pubs_sync_uses_profile_id_and_add_doi() {
    let dir = tempfile::tempdir().unwrap();
    ok(dir.path(), "init;--name;Ada Example");
    let profile = dir.path().join("profile.yml");
    let text = std::fs::read_to_string(&profile).unwrap();
    std::fs::write(&profile, format!("{text}openalex: A5000000001\n")).unwrap();
    let added = with_web(
        dir.path(),
        "add;paper;--no-prompt;--doi;10.5555/2024.1001;--set;award=Best Paper",
    );
    assert_eq!(added, "Added example2024testing to publications.bib\n");
    let out = with_web(dir.path(), "pubs;sync");
    assert!(!out.contains("example2024testing"), "{out}");
    assert!(
        out.ends_with("4 entries to review: remove `cvreview` from each once checked\n"),
        "{out}"
    );
}

#[test]
fn test_pubs_import_select_needs_someone_to_ask() {
    let dir = imported();
    let args = ["pubs", "import", "--openalex", "A5000000001", "--select"];
    let http = Recorded::example_author();
    let err = vitae_with(dir.path(), &args, &http, None)
        .unwrap_err()
        .to_string();
    assert_eq!(err, "--select needs a terminal to ask at");
    assert_eq!(http.asked.borrow().len(), 0);
    let mut picks = Script::new(&["1,2"]);
    let (_, out) = vitae_with(dir.path(), &args, &http, Some(&mut picks)).unwrap();
    assert!(
        out.ends_with("2 entries to review: remove `cvreview` from each once checked\n"),
        "{out}"
    );
    let mut none = Script::new(&[""]);
    let (_, out) = vitae_with(dir.path(), &args, &http, Some(&mut none)).unwrap();
    assert_eq!(out, "Nothing imported: none of 3 picked\n");
}

#[test]
fn test_add_asks_for_missing_fields_when_someone_can_answer() {
    let dir = imported();
    let answers = [
        "Keynote",
        "On Asking",
        "Example, Ada",
        "Example Summit",
        "",
        "2026-05",
        "",
    ];
    let mut script = Script::new(&answers);
    let http = Recorded::default();
    let (_, out) = vitae_with(dir.path(), &["add", "talk"], &http, Some(&mut script)).unwrap();
    assert_eq!(out, "Added example2026asking to publications.bib\n");
    let mut unused = Script::default();
    let args = ["add", "talk", "--no-prompt", "--set", "title=X"];
    let err = vitae_with(dir.path(), &args, &http, Some(&mut unused)).unwrap_err();
    assert!(err.to_string().contains("is missing"), "{err}");
    assert_eq!(unused.asked, Vec::<String>::new());
}

#[test]
fn test_add_doi_asks_only_for_venue_and_award() {
    let dir = imported();
    let mut script = Script::new(&["ECCE 2024", ""]);
    let args = ["add", "paper", "--doi", "10.5555/2024.1001"];
    let http = Recorded::example_author();
    let (_, out) = vitae_with(dir.path(), &args, &http, Some(&mut script)).unwrap();
    assert_eq!(out, "Added example2024testing to publications.bib\n");
    assert_eq!(script.asked.len(), 2);
    assert!(
        script.asked[0].starts_with("venueshort"),
        "{:?}",
        script.asked
    );
}

#[test]
fn test_end_without_date_on_a_position_started_this_year() {
    let dir = imported();
    let year = this_year();
    let add =
        format!("add;position;--no-prompt;--set;title=Fellow;--set;org=Lab;--set;start={year}-01");
    assert_eq!(
        ok(dir.path(), &add),
        format!("Added fellow-{year} to employment.yml\n")
    );
    let out = ok(dir.path(), &format!("end;positions;fellow-{year}"));
    assert_eq!(out, format!("Ended fellow-{year} in employment.yml\n"));
}

#[test]
fn test_export_prints_or_writes_the_snapshot() {
    let dir = imported();
    let printed = ok(dir.path(), "export");
    let json: serde_json::Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(json["schema_version"], crate::export::SCHEMA_VERSION);
    let file = dir.path().join("public/site.json");
    let out = ok(dir.path(), &format!("export;--to;{}", file.display()));
    assert_eq!(out, format!("Wrote {}\n", file.display()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), printed);
}

#[test]
fn test_schema_export_describes_the_snapshot() {
    let dir = imported();
    let schema = ok(dir.path(), "schema;export");
    assert!(schema.contains("\"schema_version\""), "{schema}");
    let err = vitae_err(dir.path(), &["schema", "nope"]);
    assert!(err.ends_with(", vitae, export"), "{err}");
}

/// An imported folder whose `vitae.toml` has a hook on `events` that
/// appends its environment to `hooks.log`, and one that fails.
fn hooked(events: &str) -> tempfile::TempDir {
    let dir = imported();
    let record = r#"echo \"$VITAE_EVENT|$VITAE_SECTION|$VITAE_ID|$VITAE_FILE\" >> hooks.log"#;
    let toml = format!(
        "[[hooks]]\non = {events}\nrun = \"{record}\"\n\n[[hooks]]\non = [\"export\"]\nrun = \"echo broken >&2; exit 4\"\n"
    );
    std::fs::write(dir.path().join("vitae.toml"), toml).unwrap();
    dir
}

/// The lines hooks have written to `hooks.log` in `dir`.
fn hook_log(dir: &std::path::Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("hooks.log")).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

#[test]
fn test_site_init_starts_once_then_has_nothing_to_do() {
    let dir = imported();
    let first = ok(dir.path(), "site;init");
    assert!(first.contains("Created site/pages/index.md\n"), "{first}");
    assert!(
        !first.contains("vitae.toml"),
        "vitae init wrote [site] already: {first}"
    );
    let again = ok(dir.path(), "site;init");
    assert!(again.starts_with("Nothing to start"), "{again}");
    let built = ok(dir.path(), "site;build;--no-pdf");
    assert!(built.starts_with("Built "), "{built}");
}

/// Output for `vitae site serve` that breaks `file` of the data folder on
/// its first flush and fails the next, which ends the preview's loop.
struct Breaking {
    /// What was printed.
    out: Vec<u8>,
    /// The data file the first flush breaks.
    file: Option<PathBuf>,
}

impl Write for Breaking {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.out.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self.file.take() {
            Some(file) => std::fs::write(file, "name: [\n"),
            None => Err(std::io::Error::other("output closed")),
        }
    }
}

#[test]
fn test_site_serve_prints_each_build_until_its_output_closes() {
    let (dir, store, _loaded) = crate::testing::loaded();
    let data = dir.path().to_string_lossy().into_owned();
    let cli = parse(&["--data", &data, "site", "serve", "--port", "0"]);
    let file = Some(store.path("profile.yml"));
    let (mut out, mut log) = (
        Breaking {
            out: Vec::new(),
            file,
        },
        Vec::new(),
    );
    let context = Context {
        http: &Recorded::default(),
        ask: None,
        log: &mut log,
        in_hook: false,
    };
    let err = run_with(&cli, &mut out, context).unwrap_err();
    assert_eq!(err.to_string(), "output closed");
    let printed = String::from_utf8(out.out).unwrap();
    for part in [
        "files changed, 0 removed)\nServing http://127.0.0.1:",
        "(built in out/site-preview; Ctrl-C stops)\n",
        "Build failed (the last good build is still served):\n",
        "profile.yml",
    ] {
        assert!(printed.contains(part), "{part} missing from {printed}");
    }
    assert!(printed.starts_with("Built "), "{printed}");
}

#[cfg(unix)]
#[test]
fn test_site_build_fires_site_hooks_only_when_files_change() {
    let dir = hooked(r#"["site"]"#);
    let out = dir.path().join("public");
    let args = format!("site;build;--no-pdf;--out;{}", out.display());
    let printed = ok(dir.path(), &args);
    assert!(
        printed.starts_with("Built ") && printed.contains("removed)"),
        "{printed}"
    );
    assert_eq!(hook_log(dir.path()), [format!("site|||{}", out.display())]);
    let again = ok(dir.path(), &args);
    assert!(again.contains("(0 files changed, 0 removed)"), "{again}");
    assert_eq!(
        hook_log(dir.path()).len(),
        1,
        "nothing changed, nothing fired"
    );
}

#[cfg(unix)]
#[test]
fn test_hooks_fire_once_per_change_with_the_change() {
    let dir = hooked(r#"["change"]"#);
    let add = "add;talk;--no-prompt;--set;type=Panel;--set;title=Hooked;--set;eventtitle=E;\
               --set;date=2026";
    ok(dir.path(), add);
    ok(
        dir.path(),
        "edit;talks;panel2026hooked;--set;eventdates=Soon",
    );
    ok(dir.path(), "fmt");
    let skipped = [
        "--no-hooks",
        "edit",
        "talks",
        "panel2026hooked",
        "--set",
        "eventdates=Later",
    ];
    assert_eq!(vitae(dir.path(), &skipped).0, ExitCode::SUCCESS);
    assert_eq!(
        hook_log(dir.path()),
        [
            "change|presentations|panel2026hooked|",
            "change|presentations|panel2026hooked|"
        ]
    );
}

#[cfg(unix)]
#[test]
fn test_hooks_fire_on_export_and_report_failures_without_failing() {
    let dir = hooked(r#"["export"]"#);
    let file = dir.path().join("site.json");
    let args = ["export", "--to", file.to_str().unwrap()];
    let (code, _, log) = vitae_logged(dir.path(), &args, &Recorded::default(), None).unwrap();
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(
        hook_log(dir.path()),
        [format!("export|||{}", file.display())]
    );
    assert_eq!(
        log,
        "broken\nwarning: hook `echo broken >&2; exit 4` failed: exit 4\n"
    );
}

#[cfg(unix)]
#[test]
fn test_run_hooks_by_hand() {
    let dir = hooked(r#"["render"]"#);
    let (code, out, _) =
        vitae_logged(dir.path(), &["hooks", "run"], &Recorded::default(), None).unwrap();
    assert_eq!(
        (code, out.as_str()),
        (ExitCode::SUCCESS, "No hooks run on `change`\n")
    );
    assert_eq!(
        vitae(dir.path(), &["hooks", "run", "--event", "render"]).0,
        ExitCode::SUCCESS
    );
    assert_eq!(hook_log(dir.path()), ["render|||"]);
    let failed = vitae_err(dir.path(), &["hooks", "run", "--event", "export"]);
    assert_eq!(failed, "hooks failed:\n1 of 1 failed");
    let off = vitae_err(dir.path(), &["--no-hooks", "hooks", "run"]);
    assert!(off.starts_with("hooks are off here"), "{off}");
}

/// The render arguments in `args`.
fn render_args(args: &[&str]) -> RenderArgs {
    let Command::Render(render) = parse(args).command else {
        panic!("not a render: {args:?}")
    };
    render
}

#[test]
fn test_options_from_maps_every_flag() {
    let args = render_args(&[
        "render",
        "mine",
        "--tex-only",
        "--form",
        "short",
        "--look",
        "fancy",
        "--color",
        "accent=111111",
        "--color",
        "accent=222222",
    ]);
    let options = options_from(&args).unwrap();
    assert_eq!(options.template, "mine");
    assert_eq!(
        (options.format, options.form),
        (Format::Tex, Some(Form::Short))
    );
    assert_eq!(options.style.look, Some(crate::style::Look::Fancy));
    let accent = options.style.colors.accent.map(String::from);
    assert_eq!(accent.as_deref(), Some("222222"), "the last one wins");
    let pdf = options_from(&render_args(&["render", "long"])).unwrap();
    assert_eq!(pdf.format, Format::Pdf);
    let bad = render_args(&["render", "long", "--color", "accent=blue"]);
    let err = options_from(&bad).unwrap_err().to_string();
    assert!(err.starts_with("--color: `blue` is not a colour"), "{err}");
}

#[test]
fn test_parse_pair_splits_at_the_first_equals_and_trims() {
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        args::parse_pair(" accent = #12=34 "),
        Ok(pair("accent", "#12=34"))
    );
    assert_eq!(args::parse_pair("accent="), Ok(pair("accent", "")));
    for bad in ["accent", "=123456", " =1"] {
        let err = args::parse_pair(bad).unwrap_err();
        assert!(err.contains("NAME=VALUE"), "{bad}: {err}");
    }
}

#[cfg(unix)]
#[test]
fn test_render_list_marks_overrides_and_fires_no_hooks() {
    let dir = hooked(r#"["render"]"#);
    let templates = dir.path().join("templates");
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::write(templates.join("long.tex.j2"), "x").unwrap();
    std::fs::write(templates.join("cv.tex.j2"), "x").unwrap();
    let out = ok(dir.path(), "render;--list");
    let first = "templates   tex   long (yours, over the built-in one), short, resume\n\
                 \x20           html  long, short, resume\n\
                 \x20           md    long, short, resume\n";
    assert!(out.starts_with(first), "{out}");
    assert!(
        out.contains("\npieces      cv.tex (yours, over the built-in ones)\n"),
        "{out}"
    );
    let lines = 8 + crate::style::Palette::ALL.len() + 1;
    assert_eq!(out.lines().count(), lines, "{out}");
    assert_eq!(hook_log(dir.path()), Vec::<String>::new());
}

#[cfg(unix)]
#[test]
fn test_render_hooks_skip_trials() {
    let dir = hooked(r#"["render"]"#);
    ok(dir.path(), "render;long;--format;tex;--look;fancy");
    ok(dir.path(), "render;long;--format;tex;--form;short");
    ok(dir.path(), "render;long;--format;tex;--year;2025");
    ok(dir.path(), "render;long;--format;tex;--section;talks");
    assert_eq!(hook_log(dir.path()), Vec::<String>::new());
    ok(dir.path(), "render;long;--format;tex");
    assert_eq!(hook_log(dir.path()).len(), 1);
}

#[test]
fn test_render_markdown_is_md() {
    let dir = imported();
    let out = ok(dir.path(), "render;short;--format;markdown");
    assert!(out.trim_end().ends_with("ada-example-short.md"), "{out}");
    let text = std::fs::read_to_string(dir.path().join("out/ada-example-short.md")).unwrap();
    assert!(text.starts_with("# Ada Example"), "{text}");
}

#[test]
fn test_render_a_period_and_sections_write_their_own_file() {
    let dir = imported();
    let out = ok(
        dir.path(),
        "render;long;--format;tex;--from;2025-01;--to;Fall 2025;--section;papers,service",
    );
    let file = "ada-example-long-2025-01-to-fall-2025-publications-service.tex";
    assert!(out.trim_end().ends_with(file), "{out}");
    let tex = std::fs::read_to_string(dir.path().join("out").join(file)).unwrap();
    assert!(tex.contains("Does Spacing Help"), "{tex}");
    let err = vitae_err(dir.path(), &["render", "long", "--section", "hobbies"]);
    assert!(err.contains("no section `hobbies`"), "{err}");
    let err = vitae_err(
        dir.path(),
        &["render", "long", "--from", "2026", "--to", "2025"],
    );
    assert!(err.contains("after it ends"), "{err}");
    assert!(Cli::try_parse_from(["vitae", "render", "--list", "--year", "2025"]).is_err());
}

#[test]
fn test_printable_shows_control_characters_as_question_marks() {
    assert_eq!(printable("ok \u{1b}[2J\u{7f}é"), "ok ?[2J?é");
}

#[test]
fn test_init_asks_whether_to_add_the_pages_workflow() {
    let workflow = |dir: &tempfile::TempDir| dir.path().join(site::workflow::FILE).exists();
    let yes = tempfile::tempdir().unwrap();
    let mut answers = Script::new(&["yes"]);
    let args = ["init", "--name", "Ada Example"];
    let (_, out) = vitae_with(yes.path(), &args, &Recorded::default(), Some(&mut answers)).unwrap();
    assert!(workflow(&yes), "{out}");
    assert!(
        answers.asked[0].contains("every push to main"),
        "{:?}",
        answers.asked
    );
    assert!(
        out.contains("Created .github/workflows/vitae-site.yml: every push to main"),
        "{out}"
    );
    let no = tempfile::tempdir().unwrap();
    let mut answers = Script::new(&["no"]);
    let (code, _) = vitae_with(no.path(), &args, &Recorded::default(), Some(&mut answers)).unwrap();
    assert!(code == ExitCode::SUCCESS && !workflow(&no));
    let quiet = tempfile::tempdir().unwrap();
    ok(quiet.path(), "init;--name;Ada Example");
    assert!(!workflow(&quiet), "nobody to ask, nothing added");
}

#[test]
fn test_init_workflow_flag_asks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut answers = Script::default();
    let args = ["init", "--name", "Ada Example", "--workflow"];
    let (code, _) =
        vitae_with(dir.path(), &args, &Recorded::default(), Some(&mut answers)).unwrap();
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(answers.asked.is_empty() && dir.path().join(site::workflow::FILE).exists());
}

#[test]
fn test_init_workflow_inside_a_repository_leaves_a_usable_folder() {
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir(repo.path().join(".git")).unwrap();
    let data = repo.path().join("cv");
    let err = vitae_err(&data, &["init", "--name", "Ada Example", "--workflow"]);
    assert!(
        err.contains("inside the git repository") && err.contains("`vitae site workflow` adds"),
        "{err}"
    );
    assert!(!data.join(site::workflow::FILE).exists());
    ok(&data, "check");
}

#[test]
fn test_site_workflow_writes_then_updates_it_and_warns_of_private_yml() {
    let dir = imported();
    let private = dir.path().join("private.yml");
    if private.exists() {
        std::fs::remove_file(&private).unwrap();
    }
    let first = ok(dir.path(), "site;workflow");
    assert!(
        first.starts_with("Created .github/workflows/vitae-site.yml"),
        "{first}"
    );
    assert!(first.contains("set Source to \"GitHub Actions\"") && first.contains(".github.io"));
    assert!(!first.contains("list private.yml"), "{first}");
    std::fs::write(&private, "phone: 555-0100\n").unwrap();
    let again = ok(dir.path(), "site;workflow;--branch;trunk");
    assert!(
        again.starts_with("Updated ") && again.contains("every push to trunk"),
        "{again}"
    );
    assert!(again.contains("list private.yml in .gitignore"), "{again}");
    let err = vitae_err(dir.path(), &["site", "workflow", "--branch", "a b"]);
    assert!(err.contains("not a branch name"), "{err}");
}

//! Smoke tests for the `vitae` binary: parse, run, exit code, stdout/stderr.

use std::process::Output;

mod common;

/// Runs the built `vitae` binary with `args`, apart from the developer's
/// environment.
fn vitae(args: &[&str]) -> std::io::Result<Output> {
    common::vitae(args).output()
}

/// A new data folder whose one hook, on every change, prints `HOOK-SAID`
/// and appends a line to `ran.log`.
fn hooked() -> tempfile::TempDir {
    common::hooked("echo HOOK-SAID; echo ran >> ran.log")
}

/// The arguments that add a talk.
const ADD_TALK: [&str; 11] = [
    "add",
    "talk",
    "--no-prompt",
    "--set",
    "type=Panel",
    "--set",
    "title=T",
    "--set",
    "event=E",
    "--set",
    "date=2026",
];

#[test]
fn test_main_io_error_is_printed_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plain");
    std::fs::write(&file, "").unwrap();
    let out = common::vitae_in(&file, &["fmt"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.matches("does not exist").count() + stderr.matches("os error").count() == 1,
        "{stderr}"
    );
}

#[test]
fn test_main_no_args_is_a_usage_error() {
    let out = vitae(&[]).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("Usage: vitae"));
}

#[test]
fn test_main_unknown_flag_exits_usage_error() {
    let out = vitae(&["--bogus"]).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--bogus"));
}

#[test]
fn test_main_version_prints_package_version() {
    let out = vitae(&["--version"]).unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(env!("CARGO_PKG_VERSION")),
        "stdout: {stdout}"
    );
}

#[test]
fn test_main_error_goes_to_stderr_with_exit_one() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("none");
    let out = common::vitae_in(&missing, &["list"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("error: 1 problem in the data folder"),
        "{stderr}"
    );
}

#[test]
fn test_main_init_then_check_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    common::succeed(&data, &["init", "--name", "Ada Example"]);
    common::succeed(&data, &["check"]);
}

#[cfg(unix)]
#[test]
fn test_main_hook_output_goes_to_stderr_never_stdout() {
    let dir = hooked();
    let out = common::succeed(dir.path(), &ADD_TALK);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "Added t-2026 to presentations.yml\n"
    );
    assert_eq!(String::from_utf8_lossy(&out.stderr), "HOOK-SAID\n");
}

#[cfg(unix)]
#[test]
fn test_main_hooks_do_not_fire_inside_a_hook() {
    let dir = hooked();
    let out = common::vitae_in(dir.path(), &ADD_TALK)
        .env("VITAE_HOOK", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(!dir.path().join("ran.log").exists());
}

#[test]
fn test_main_render_takes_a_style_of_its_own() {
    let dir = common::new_folder();
    let args = [
        "render",
        "long",
        "--format",
        "tex",
        "--look",
        "fancy",
        "--palette",
        "harbor",
        "--color",
        "accent=123456",
    ];
    let stdout = String::from_utf8(common::succeed(dir.path(), &args).stdout).unwrap();
    let path = stdout.trim().strip_prefix("Wrote ").unwrap();
    assert!(
        path.ends_with("ada-example-long-fancy-harbor-custom.tex"),
        "{path}"
    );
    let tex = std::fs::read_to_string(path).unwrap();
    assert!(tex.contains(r"\band{") && tex.contains(r"\definecolor{accent}{HTML}{123456}"));
    let plain = common::succeed(dir.path(), &["render", "long", "--tex-only"]).stdout;
    assert!(
        String::from_utf8(plain)
            .unwrap()
            .trim()
            .ends_with("ada-example-long.tex")
    );
}

#[test]
fn test_main_render_writes_a_web_page() {
    let dir = common::new_folder();
    let stdout = common::succeed(dir.path(), &["render", "resume", "--format", "html"]).stdout;
    let stdout = String::from_utf8(stdout).unwrap();
    let path = stdout.trim().strip_prefix("Wrote ").unwrap();
    assert!(path.ends_with("ada-example-resume.html"), "{path}");
    let html = std::fs::read_to_string(path).unwrap();
    assert!(html.starts_with("<!doctype html>") && html.contains("<h1>Ada Example</h1>"));
}

#[test]
fn test_main_site_builds_the_academic_sample() {
    let out = tempfile::tempdir().unwrap();
    let site = out.path().join("site");
    let academic = common::project("samples/academic");
    let args = ["site", "build", "--no-pdf", "--out", site.to_str().unwrap()];
    let printed = String::from_utf8(common::succeed(&academic, &args).stdout).unwrap();
    assert!(printed.starts_with("Built 10 pages"), "{printed}");
    let home = std::fs::read_to_string(site.join("index.html")).unwrap();
    for part in [
        r#"<img class="portrait" src="/images/maya.svg""#,
        r#"<li><a href="/lab/">The Lab</a></li>"#,
        "I study how people learn to program",
        r#"<link rel="canonical" href="https://maya-okafor.example.org/">"#,
    ] {
        assert!(home.contains(part), "{part} missing from the home page");
    }
    let lab = std::fs::read_to_string(site.join("lab/index.html")).unwrap();
    assert!(lab.contains(r#"<div class="cards">"#) && site.join("images/maya.svg").exists());
    assert!(
        std::fs::read_to_string(site.join("sitemap.xml"))
            .unwrap()
            .contains("/lab/")
    );
}

#[test]
fn test_main_render_rejects_unknown_choices_and_says_why() {
    let dir = common::new_folder();
    let color = |pair| vec!["render", "long", "--format", "tex", "--color", pair];
    let cases: [(Vec<&str>, &str); 7] = [
        (color("background=FFFFFF"), "no colour `background`"),
        (color("accent=blue"), "six hex digits"),
        (color("=123456"), "is not NAME=VALUE"),
        (vec!["render", "long", "--palette", "neon"], "neon"),
        (
            vec!["render", "long", "--tex-only", "--format", "pdf"],
            "cannot be used with",
        ),
        (vec!["render", "--list", "long"], "cannot be used with"),
        (vec!["render"], "required"),
    ];
    for (args, want) in cases {
        let out = common::vitae_in(dir.path(), &args).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains(want),
            "{args:?}: {stderr}"
        );
    }
}

#[test]
fn test_main_render_list_shows_every_choice() {
    let dir = common::new_folder();
    std::fs::create_dir_all(dir.path().join("templates")).unwrap();
    std::fs::write(dir.path().join("templates/mine.tex.j2"), "x").unwrap();
    let listed = common::succeed(dir.path(), &["render", "--list"]).stdout;
    let listed = String::from_utf8(listed).unwrap();
    for line in [
        "templates   tex   long, short, resume, mine (yours)",
        "            html  long, short, resume",
        "formats     pdf, tex, html",
        "looks       plain, fancy",
        "palettes    name name_text contact contact_text accent highlight muted",
        "  crimson   7A1F2B FFFFFF 5E6469 FFFFFF 7A1F2B 9B2335 5E5E5E",
        "vitae.toml  plain, ink: 1F2A33",
    ] {
        assert!(listed.contains(line), "{line:?} missing from:\n{listed}");
    }
}

#[test]
fn test_main_render_list_takes_global_flags_after_it() {
    let dir = common::new_folder();
    let data = dir.path().to_str().unwrap();
    let args = ["render", "--list", "--data", data, "--no-hooks"];
    let out = common::vitae(&args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

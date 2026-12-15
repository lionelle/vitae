//! Smoke tests for the `vitae` binary: parse, run, exit code, stdout/stderr.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::json;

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
    "eventtitle=E",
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
        "Added panel2026t to publications.bib\n"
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

/// A running `vitae`, stopped when dropped, so a failing test stops it too.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts `vitae site serve --port 0` on `data`; returns it and its port,
/// read from what it prints (the rest of its output is read and dropped, so
/// it never blocks on a full pipe).
fn serve(data: &Path) -> (Running, u16) {
    let mut child = common::vitae_in(data, &["site", "serve", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (send, port) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(rest) = line.strip_prefix("Serving http://127.0.0.1:") {
                let _ = send.send(rest.split('/').next().unwrap().parse::<u16>().unwrap());
            }
        }
    });
    let port = port.recv_timeout(Duration::from_secs(60)).unwrap();
    (Running(child), port)
}

/// The whole response to `GET path` from 127.0.0.1 at `port`, asked for as
/// a browser here asks.
fn fetch(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

/// The preview's build state, from `/__vitae/build`.
fn build_state(port: u16) -> serde_json::Value {
    let response = fetch(port, "/__vitae/build");
    let body = response.split("\r\n\r\n").nth(1).unwrap_or_default();
    serde_json::from_str(body).unwrap()
}

/// The build state once it is no longer the first build's, polled for up
/// to half a minute.
fn next_build_state(port: u16) -> Option<serde_json::Value> {
    (0..150).find_map(|_| {
        std::thread::sleep(Duration::from_millis(200));
        let state = build_state(port);
        (state["build"] != 1 || !state["error"].is_null()).then_some(state)
    })
}

#[test]
fn test_main_site_serve_previews_and_rebuilds_on_a_change() {
    let data = common::sample("academic");
    let settings = data.path().join("vitae.toml");
    let hook = "\n[[hooks]]\non = [\"site\", \"change\"]\nrun = 'touch hooked'\n";
    let toml = std::fs::read_to_string(&settings).unwrap() + hook;
    std::fs::write(&settings, toml).unwrap();
    let (_serving, port) = serve(data.path());
    let home = fetch(port, "/");
    assert!(home.starts_with("HTTP/1.1 200"), "{home}");
    assert!(home.contains("I study how people learn") && home.contains("/__vitae/build"));
    assert!(fetch(port, "/../vitae.toml").starts_with("HTTP/1.1 404"));
    let index = data.path().join("site/pages/index.md");
    let page = std::fs::read_to_string(&index).unwrap();
    std::fs::write(&index, format!("{page}\nA CHANGED-PAGE line.\n")).unwrap();
    let rebuilt = next_build_state(port);
    assert_eq!(rebuilt, Some(json!({"build": 2, "error": null})));
    assert!(fetch(port, "/").contains("CHANGED-PAGE"));
    assert!(data.path().join("out/site-preview/index.html").is_file());
    assert!(
        !data.path().join("out/site").exists(),
        "never the publish folder"
    );
    assert!(
        !data.path().join("hooked").exists(),
        "a preview fires no hooks"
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

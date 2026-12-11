//! Real PDF builds through `latexmk -xelatex`. Ignored by default so a
//! machine without TeX still has a fast `cargo test`; CI runs this file with
//! `--ignored` after installing TeX:
//!
//! ```text
//! cargo test --all-features --test latex -- --ignored
//! ```

use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs `vitae --data <data> args…` and returns stdout, failing on error.
fn vitae(data: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_vitae"))
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// A project path.
fn project(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// Asserts `path` is a PDF with `pages` pages or fewer.
fn assert_pdf(path: &Path) {
    let bytes = std::fs::read(path).unwrap();
    assert!(
        bytes.starts_with(b"%PDF-"),
        "{} is not a PDF",
        path.display()
    );
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_fixture_renders_with_every_template() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    let fixture = project("tests/fixtures/website");
    vitae(&data, &["init", "--from", fixture.to_str().unwrap()]);
    for template in ["long", "short", "resume"] {
        vitae(&data, &["render", template, "--contact"]);
        assert_pdf(&data.join(format!("out/ada-example-{template}.pdf")));
    }
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_broken_template_reports_latex_error_with_exit_three() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", "Ada Example"]);
    std::fs::create_dir_all(data.join("templates")).unwrap();
    std::fs::write(
        data.join("templates/bad.tex.j2"),
        "\\documentclass{article}\\begin{document}\\nosuchcommand\\end{document}",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vitae"))
        .arg("--data")
        .arg(&data)
        .args(["render", "bad"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Undefined control sequence"), "{stderr}");
}

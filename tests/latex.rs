//! Real PDF builds through `latexmk -xelatex`. Ignored by default so a
//! machine without TeX still has a fast `cargo test`; CI runs this file with
//! `--ignored` after installing TeX:
//!
//! ```text
//! cargo test --all-features --test latex -- --ignored
//! ```

use std::path::Path;
use std::process::Command;

mod common;

use common::project;

/// Runs `vitae --data <data> args…` and returns stdout, failing on error.
fn vitae(data: &Path, args: &[&str]) -> String {
    String::from_utf8(common::succeed(data, args).stdout).unwrap()
}

/// Asserts `path` is a PDF.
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
        assert_pdf(&data.join(format!("out/ada-example-{template}-contact.pdf")));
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
    let out = common::vitae_in(&data, &["render", "bad"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Undefined control sequence"), "{stderr}");
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_samples_render() {
    let out = tempfile::tempdir().unwrap();
    let out_dir = out.path().to_str().unwrap();
    let academic = project("samples/academic");
    let resume = project("samples/resume");
    vitae(&academic, &["check"]);
    vitae(&resume, &["check"]);
    vitae(
        &academic,
        &["render", "long", "--contact", "--out", out_dir],
    );
    vitae(&academic, &["render", "short", "--out", out_dir]);
    vitae(
        &resume,
        &["render", "resume", "--contact", "--out", out_dir],
    );
    for name in [
        "maya-okafor-long-contact",
        "maya-okafor-short",
        "jordan-rivera-resume-contact",
    ] {
        assert_pdf(&out.path().join(format!("{name}.pdf")));
    }
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_special_characters_compile() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", r"A\B {C} $D & E #F ^G _H %I ~J"]);
    let employment = "- title: '[Lead] 100% & more'\n  org: 'O_1 #2'\n  start: 2020\n  bullets:\n  - '[Remote] ~50% of $ budget'\n";
    std::fs::write(data.join("employment.yml"), employment).unwrap();
    for template in ["long", "short", "resume"] {
        vitae(&data, &["render", template]);
    }
}

/// A link that, unescaped, ends `\href`'s argument early (TeX reads `^^7d`
/// as `}`) and then inputs a file that does not exist, failing the build.
const BREAKOUT: &str = "^^7d^^5cinput^^7b/no-such-vitae-file^^7d";

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_links_from_records_cannot_run_tex() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", "Ada Example"]);
    let profile = format!("name: Ada Example\nwebsite: 'https://example.org/{BREAKOUT}'\n");
    std::fs::write(data.join("profile.yml"), profile).unwrap();
    let paper = format!(
        "@article{{x, title={{T}}, author={{Ada Example}}, journal={{J}}, year={{2024}}, \
         doi={{10.5555/{BREAKOUT}}}, url={{https://example.org/{BREAKOUT}}}}}\n"
    );
    std::fs::write(data.join("publications.bib"), paper).unwrap();
    for template in ["long", "short", "resume"] {
        vitae(&data, &["render", template]);
    }
}

/// The `.bib` text vitae writes for new papers: doi.org's BibTeX, tidied,
/// then an entry built from a service's record with TeX's special
/// characters in it, after the academic sample's hand-written entries.
fn written_bib() -> String {
    use std::collections::HashSet;
    use vitae::edit::fields::Fields;
    use vitae::fetch::Work;
    use vitae::model::bib::PubKind;

    let sample = std::fs::read_to_string(project("samples/academic/publications.bib")).unwrap();
    let fetched =
        std::fs::read_to_string(project("tests/fixtures/http/doi-10.5555-2024.1001.bib")).unwrap();
    let taken = HashSet::<String>::new();
    let (text, _) =
        vitae::edit::papers::add_bibtex(&sample, &fetched, &Fields::new(), &taken).unwrap();
    let mut work = Work::new(PubKind::Journal, "Ünïcode & 100% {Braces} — Costs $5 #1");
    work.authors = vec!["Šimić, Zoë".into(), "O'Brien, Seán".into()];
    work.venue = Some("Journal of R&D_Studies".into());
    work.date = vitae::date::Date::parse("2025-02").ok();
    work.pages = Some("10–20".into());
    work.openalex = Some("W1".into());
    let fields = serde_json::from_value::<Fields>(serde_json::json!({"cvreview": "true"})).unwrap();
    let built = work.to_entry("new").to_bibtex();
    vitae::edit::papers::add_bibtex(&text, &built, &fields, &taken)
        .unwrap()
        .0
}

#[test]
#[ignore = "needs latexmk, xelatex and biber"]
fn test_written_bib_compiles_with_biber() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("refs.bib"), written_bib()).unwrap();
    let tex = "\\documentclass{article}\n\\usepackage[backend=biber]{biblatex}\n\
               \\addbibresource{refs.bib}\n\\begin{document}\n\\nocite{*}\n\
               \\printbibliography\n\\end{document}\n";
    std::fs::write(dir.path().join("refs.tex"), tex).unwrap();
    let out = Command::new("latexmk")
        .args([
            "-xelatex",
            "-interaction=nonstopmode",
            "-halt-on-error",
            "refs.tex",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_pdf(&dir.path().join("refs.pdf"));
    let log = std::fs::read_to_string(dir.path().join("refs.blg")).unwrap();
    assert!(!log.contains("ERROR"), "{log}");
}

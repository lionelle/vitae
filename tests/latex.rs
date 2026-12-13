//! Real PDF builds through `latexmk -xelatex`. Ignored by default so a
//! machine without TeX still has a fast `cargo test`; CI runs this file with
//! `--ignored` after installing TeX, biber and `pdftotext` (poppler-utils):
//!
//! ```text
//! cargo test --all-features --test latex -- --ignored
//! ```

use std::fmt::Write as _;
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

/// One-line bullets `detail 1` to `detail n`, as YAML list items at `indent`.
fn details(indent: &str, n: usize) -> String {
    (1..=n).fold(String::new(), |mut out, i| {
        writeln!(out, "{indent}- detail {i}").unwrap();
        out
    })
}

/// Makes a name wrap onto a second line.
const LONG: &str = "with a name long enough to wrap onto a second line of the page, \
                    the way the longest names of places, schools and courses do";

/// Writes a CV with headings of many kinds (section titles, opening notes,
/// group headings, entries and course titles, some long enough to wrap),
/// where every entry has bullets and only bullets say "detail". `lead`
/// bullets on the first job move everything after it down, a line at a
/// time. Which kinds land at the foot of a page depends on the fonts.
fn crowded(data: &Path, lead: usize) {
    let profile = "name: Ada Example\nteaching_summary: Opening note on teaching.\n";
    save(data, "profile.yml", profile);
    let first = format!(
        "- title: First Role\n  org: First Org\n  start: 2000\n  bullets:\n{}",
        details("  ", lead)
    );
    let twelve = |each: fn(usize) -> String| (1..=12).map(each).collect::<String>();
    save(data, "employment.yml", &(first + &twelve(job)));
    let grants = format!("note: Opening note on grants.\nitems:\n{}", twelve(grant));
    save(data, "grants.yml", &grants);
    save(data, "service.yml", &twelve(group));
    save(data, "teaching.yml", &twelve(course));
    short_sections(data);
}

/// Job `i`, with one to five bullets; every fourth at a long-named place.
fn job(i: usize) -> String {
    let bullets = details("  ", 1 + i % 5);
    let (year, org) = (2000 + i, if i.is_multiple_of(4) { LONG } else { "" });
    format!("- title: Role {i}\n  org: Org {i} {org}\n  start: {year}\n  bullets:\n{bullets}")
}

/// Grant `i`, with one to four bullets.
fn grant(i: usize) -> String {
    let bullets = details("  ", 1 + i % 4);
    let year = 2000 + i;
    format!("- title: Grant {i}\n  year: {year}\n  bullets:\n{bullets}")
}

/// Course `i`, at one of three schools (one long-named), with one to four
/// bullets; every other course has a long name.
fn course(i: usize) -> String {
    let bullets = details("  ", 1 + i % 4);
    let school = if i.is_multiple_of(3) { LONG } else { "" };
    let title = if i.is_multiple_of(2) { LONG } else { "" };
    format!(
        "- title: Course {i} {title}\n  school: School {} {school}\n  bullets:\n{bullets}",
        i % 3
    )
}

/// Service group `i`: two roles, each with one to three bullets.
fn group(i: usize) -> String {
    let notes = details("    ", 1 + i % 3);
    let year = 2000 + i;
    let role = format!(
        "  - name: Committee {i}\n    level: University\n    start: {year}\n    notes:\n{notes}"
    );
    let board = role.replace("Committee", "Board");
    format!("- group: Group {i}\n  roles:\n{role}{board}")
}

/// Writes eight short user-defined sections, in both the long CV and the
/// résumé: many section headings, landing all over the page.
fn short_sections(data: &Path) {
    std::fs::create_dir_all(data.join("sections")).unwrap();
    for i in 1..=8 {
        let mut text =
            format!("title: Extra {i}\nlayout: dated\nforms: [long, resume]\nentries:\n");
        for j in 1..=1 + i % 2 {
            let lines = details("  ", 1 + (i + j) % 3);
            write!(
                text,
                "- title: Item {j}\n  start: 2020\n  details:\n{lines}"
            )
            .unwrap();
        }
        save(data, &format!("sections/extra-{i}.yml"), &text);
    }
}

/// Writes `text` to `file` in the data folder.
fn save(data: &Path, file: &str, text: &str) {
    std::fs::write(data.join(file), text).unwrap();
}

/// The last line of text on every page but the last, footer left out.
fn page_ends(pdf: &Path) -> Vec<String> {
    let out = Command::new("pdftotext")
        .args(["-layout".as_ref(), pdf.as_os_str(), "-".as_ref()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "pdftotext failed on {}",
        pdf.display()
    );
    let text = String::from_utf8(out.stdout).unwrap();
    // pdftotext ends every page with a form feed: the last piece is empty.
    let pages: Vec<&str> = text.split('\u{c}').collect();
    let full = pages.len().saturating_sub(2);
    pages[..full]
        .iter()
        .map(|page| {
            // Gaps in -layout output vary with the fonts: one space each.
            let mut lines = page
                .lines()
                .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
            let last = lines.rfind(|l| !l.is_empty() && !l.contains("| CV"));
            last.unwrap_or_default()
        })
        .collect()
}

/// Renders `template` and returns its page ends that are not a bullet, as
/// "template, lead, page: line".
fn strands(data: &Path, template: &str, lead: usize) -> Vec<String> {
    vitae(data, &["render", template]);
    let ends = page_ends(&data.join(format!("out/ada-example-{template}.pdf")));
    assert!(
        !ends.is_empty(),
        "{template}: one page only; the test needs more"
    );
    let ends = ends.into_iter().enumerate();
    ends.filter(|(_, line)| !line.starts_with("• detail"))
        .map(|(page, line)| format!("{template}, lead {lead}, page {}: {line}", page + 1))
        .collect()
}

#[test]
#[ignore = "needs latexmk, xelatex and pdftotext"]
fn test_headings_never_end_a_page() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", "Ada Example"]);
    let mut stranded = Vec::new();
    for lead in 1..=8 {
        crowded(&data, lead);
        for template in ["long", "resume"] {
            stranded.extend(strands(&data, template, lead));
        }
    }
    assert!(
        stranded.is_empty(),
        "pages end on a heading:\n{}",
        stranded.join("\n")
    );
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

//! Real PDF builds through `latexmk -xelatex`. Ignored by default so a
//! machine without TeX still has a fast `cargo test`; CI runs this file with
//! `--ignored` after installing TeX, biber and `pdftotext` (poppler-utils):
//!
//! ```text
//! memcap cargo test --all-features --test latex -- --ignored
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

/// Builds `tex` in `dir` with latexmk, failing on a LaTeX error.
fn latexmk(dir: &Path, tex: &str) {
    let out = Command::new("latexmk")
        .args([
            "-xelatex",
            "-interaction=nonstopmode",
            "-halt-on-error",
            tex,
        ])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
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
    for look in ["plain", "fancy"] {
        save(
            &data,
            "vitae.toml",
            &format!("[style]\nlook = \"{look}\"\n"),
        );
        for template in ["long", "short", "resume"] {
            vitae(&data, &["render", template, "--contact"]);
            assert_pdf(&data.join(format!("out/ada-example-{template}-contact.pdf")));
        }
    }
    vitae(
        &data,
        &["render", "long", "--look", "plain", "--palette", "plum"],
    );
    assert_pdf(&data.join("out/ada-example-long-plain-plum.pdf"));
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
    // The TeX is kept beside, for the line numbers in the error.
    assert!(stderr.contains("line numbers refer to"), "{stderr}");
    assert!(data.join("out/ada-example-bad.tex").exists());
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
fn test_a_period_and_some_sections_render() {
    let out = tempfile::tempdir().unwrap();
    let out_dir = out.path().to_str().unwrap();
    let academic = project("samples/academic");
    vitae(
        &academic,
        &["render", "long", "--year", "2019", "--out", out_dir],
    );
    let academic_year = [
        "render",
        "short",
        "--from",
        "2025-07",
        "--to",
        "2026-06",
        "--section",
        "talks,service",
        "--out",
        out_dir,
    ];
    vitae(&academic, &academic_year);
    for name in [
        "maya-okafor-long-2019",
        "maya-okafor-short-2025-07-to-2026-06-presentations-service",
    ] {
        assert_pdf(&out.path().join(format!("{name}.pdf")));
    }
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_pdf_built_twice_from_the_same_data_is_the_same_file() {
    let out = tempfile::tempdir().unwrap();
    let academic = project("samples/academic");
    let render = |dir: &str| {
        let out_dir = out.path().join(dir);
        vitae(
            &academic,
            &["render", "short", "--out", out_dir.to_str().unwrap()],
        );
        std::fs::read(out_dir.join("maya-okafor-short.pdf")).unwrap()
    };
    let first = render("a");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert!(
        first == render("b"),
        "the PDF changed though the data did not"
    );
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_site_build_publishes_the_pdfs() {
    let out = tempfile::tempdir().unwrap();
    let site = out.path().join("site");
    let academic = project("samples/academic");
    let printed = vitae(
        &academic,
        &["site", "build", "--out", site.to_str().unwrap()],
    );
    assert!(printed.starts_with("Built "), "{printed}");
    for name in ["long", "short", "resume"] {
        assert_pdf(&site.join(format!("cv/maya-okafor-{name}.pdf")));
    }
    let cv = std::fs::read_to_string(site.join("cv/index.html")).unwrap();
    assert!(
        cv.contains(r#"<a href="/cv/maya-okafor-long.pdf">"#),
        "{cv}"
    );
    let text = page_lines(&site.join("cv/maya-okafor-long.pdf"))
        .concat()
        .join("\n");
    assert!(text.contains("Gradeflow"), "the sample shows projects");
    assert!(
        !text.contains("Lab Wiki"),
        "site: false stays off the site's PDF"
    );
    let again = vitae(
        &academic,
        &["site", "build", "--out", site.to_str().unwrap()],
    );
    assert!(again.contains("(0 files changed, 0 removed)"), "{again}");
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_special_characters_compile() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", r"A\B {C} $D & E #F ^G _H %I ~J"]);
    let employment = "- title: '[Lead] 100% & more'\n  org: 'O_1 #2'\n  start: 2020\n  bullets:\n  - '[Remote] ~50% of $ budget'\n";
    std::fs::write(data.join("employment.yml"), employment).unwrap();
    // A link with `&`, `#` and `%` in a table cell: a news title, and the
    // plain header's website.
    let link = "https://example.org/a_b?x=1&y=50%25#top";
    let news =
        format!("- title: '100% & more'\n  url: '{link}'\n  source: 'S & T'\n  date: 2025\n");
    std::fs::write(data.join("news.yml"), news).unwrap();
    let projects = format!(
        "- title: 'R&D #1 ~50%'\n  description: '$5 & a {{brace}}'\n  url: '{link}'\n  role: 'lead_dev'\n  start: 2020\n"
    );
    std::fs::write(data.join("projects.yml"), projects).unwrap();
    std::fs::write(
        data.join("vitae.toml"),
        "[cv]\nshow = [\"news\", \"projects\"]\n",
    )
    .unwrap();
    let profile = std::fs::read_to_string(data.join("profile.yml")).unwrap();
    std::fs::write(
        data.join("profile.yml"),
        format!("{profile}website: '{link}'\n"),
    )
    .unwrap();
    for template in ["long", "short", "resume"] {
        vitae(&data, &["render", template]);
    }
}

/// A link that, unescaped, ends `\href`'s argument early (TeX reads `^^7d`
/// as `}`) and then inputs a file that does not exist, failing the build.
const BREAKOUT: &str = "^^7d^^5cinput^^7b/no-such-vitae-file^^7d";

#[test]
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
    // Such links never reach TeX: the folder is refused before a render
    // (and, should one get through, `escape_url` percent-encodes `^`).
    let out = common::vitae_in(&data, &["render", "long"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    for field in ["profile.yml website", "[x] url"] {
        assert!(stderr.contains(field), "{field} missing from: {stderr}");
    }
}

/// Bullets `detail 1` to `detail n`, as YAML list items at `indent`: one
/// line each, but the second goes on to wrap onto three lines or more.
fn details(indent: &str, n: usize) -> String {
    (1..=n).fold(String::new(), |mut out, i| {
        let rest = if i == WRAPPED {
            format!(" {WRAPS} {ENDS}")
        } else {
            String::new()
        };
        writeln!(out, "{indent}- detail {i}{rest}").unwrap();
        out
    })
}

/// Which bullet of an entry wraps.
const WRAPPED: usize = 2;

/// Makes a bullet wrap onto three lines or more, so a page break inside it
/// can leave one line alone at the foot of a page (an orphan) or at the
/// head of the next (a widow).
const WRAPS: &str = "opens a bullet that runs long enough to wrap onto three lines of the \
                     page, the way a long citation or a full account of one piece of work \
                     does with all the names, places, dates and numbers it needs, so a page \
                     could break after its first line or after its second, and here it";

/// The last word of a bullet that wraps, and of no other line of the CV:
/// `ends_bullet` relies on it.
const ENDS: &str = "ends";

/// Makes a name wrap onto a second line.
const LONG: &str = "with a name long enough to wrap onto a second line of the page, \
                    the way the longest names of places, schools and courses do";

/// Writes a CV with headings of many kinds (section titles, opening notes,
/// group headings, entries and course titles, some long enough to wrap),
/// where every entry has bullets, some of three lines or more, and only bullets say
/// "detail". `lead` one-line bullets on the first job move everything after
/// it down, a line at a time. Which kinds land at the foot of a page depends
/// on the fonts.
fn crowded(data: &Path, lead: usize) {
    // A website and ORCID fill the fancy look's band, as most CVs do.
    let profile = "name: Ada Example\nwebsite: https://ada.example.com\n\
                   orcid: 0000-0000-0000-0000\nteaching_summary: Opening note on teaching.\n";
    save(data, "profile.yml", profile);
    let first = format!(
        "- title: First Role\n  org: First Org\n  start: 2000\n  bullets:\n{}",
        "  - detail 1\n".repeat(lead)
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

/// The lines of text on each page, footer and blank lines left out.
fn page_lines(pdf: &Path) -> Vec<Vec<String>> {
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
    let mut pages: Vec<Vec<String>> = text
        .split('\u{c}')
        .map(|page| {
            // Gaps in -layout output vary with the fonts: one space each.
            let lines = page
                .lines()
                .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
            lines
                .filter(|l| !l.is_empty() && !l.contains("| CV"))
                .collect()
        })
        .collect();
    // pdftotext ends every page with a form feed: the last piece is empty.
    let rest = pages.pop();
    assert_eq!(
        rest,
        Some(Vec::new()),
        "pdftotext's text does not end a page"
    );
    pages
}

/// The label pdftotext prints before every bullet.
const BULLET: &str = "• ";

/// Whether `line` is a whole one-line bullet, `• detail N`.
fn one_line_bullet(line: &str) -> bool {
    let n = line
        .strip_prefix(BULLET)
        .and_then(|l| l.strip_prefix("detail "));
    n.is_some_and(|n| n.parse::<usize>().is_ok())
}

/// Whether `line` is the last line of a bullet: a one-line bullet, or the
/// end of one that wraps.
fn ends_bullet(line: &str) -> bool {
    one_line_bullet(line) || line.rsplit(' ').next() == Some(ENDS)
}

/// Whether `line` is the first line of a bullet.
fn opens_bullet(line: &str) -> bool {
    line.starts_with(BULLET)
}

/// Whether `line` is the first line of a bullet that goes on.
fn opens_wrap(line: &str) -> bool {
    opens_bullet(line) && !ends_bullet(line)
}

/// Asserts the long bullet wraps onto three lines or more: on two, either
/// penalty alone would keep it whole, and the test could not tell them apart.
fn assert_wraps(template: &str, pages: &[Vec<String>]) {
    let lines: Vec<&String> = pages.iter().flatten().collect();
    let first = lines.iter().position(|l| opens_wrap(l));
    let first = first.unwrap_or_else(|| panic!("{template}: no bullet wraps"));
    assert!(
        !ends_bullet(lines[first + 1]),
        "{template}: the long bullet wraps onto two lines only:\n{:#?}",
        &lines[first..first + 2]
    );
}

/// What is wrong with the foot of `page`, before `next`, if anything: an
/// empty page, a heading, one line of a bullet alone on either page, or one
/// bullet of a list.
fn wrong_end(page: &[String], next: &[String]) -> Option<&'static str> {
    let Some(last) = page.last() else {
        return Some("an empty page");
    };
    if !ends_bullet(last) {
        return wrong_inside(page, next);
    }
    if !next.first().is_some_and(|l| opens_bullet(l)) {
        return None;
    }
    // The page breaks a list between two bullets: two stay on each page.
    match (bullets_at_foot(page), bullets_at_head(next)) {
        (1, _) => Some("a lone first bullet"),
        (_, 1) => Some("a lone last bullet"),
        _ => None,
    }
}

/// What is wrong with the foot of `page`, which does not end a bullet: a
/// heading, or a bullet broken with one line alone on either page.
fn wrong_inside(page: &[String], next: &[String]) -> Option<&'static str> {
    // Back to the line that ends a bullet or opens one that goes on: if it
    // opens one, the page ends inside that bullet.
    let back = page.iter().rposition(|l| ends_bullet(l) || opens_wrap(l));
    let Some(back) = back.filter(|&at| opens_wrap(&page[at])) else {
        return Some("a heading");
    };
    let after = next.iter().position(|l| ends_bullet(l));
    let after = after.expect("a bullet a page break splits ends on the next page") + 1;
    match (page.len() - back, after) {
        (1, _) => Some("an orphan"),
        (_, 1) => Some("a widow"),
        _ => None,
    }
}

/// How many bullets the head of a page holds, down to a heading.
fn bullets_at_head(lines: &[String]) -> usize {
    bullets_in(lines.iter(), opens_bullet, ends_bullet)
}

/// How many bullets the foot of a page holds, back to a heading.
fn bullets_at_foot(lines: &[String]) -> usize {
    bullets_in(lines.iter().rev(), ends_bullet, opens_bullet)
}

/// How many whole bullets `lines` hold before anything else, where `first`
/// and `last` tell a bullet's first and last line in the order they come.
fn bullets_in<'a>(
    lines: impl Iterator<Item = &'a String>,
    first: fn(&str) -> bool,
    last: fn(&str) -> bool,
) -> usize {
    let (mut count, mut inside) = (0, false);
    for line in lines {
        if !inside && !first(line) {
            break;
        }
        count += usize::from(!inside);
        inside = !last(line);
    }
    count
}

/// Renders `template` and returns what is wrong with where its pages end, as
/// "template, lead, page: what: last line".
fn strands(data: &Path, template: &str, lead: usize) -> Vec<String> {
    vitae(data, &["render", template]);
    let pages = page_lines(&data.join(format!("out/ada-example-{template}.pdf")));
    assert!(
        pages.len() > 1,
        "{template}: one page only; the test needs more"
    );
    assert_wraps(template, &pages);
    let pairs = pages.windows(2).enumerate();
    pairs
        .filter_map(|(i, pair)| {
            let what = wrong_end(&pair[0], &pair[1])?;
            let line = pair[0].last().map_or("", String::as_str);
            Some(format!(
                "{template}, lead {lead}, page {}: {what}: {line}",
                i + 1
            ))
        })
        .collect()
}

#[test]
#[ignore = "needs latexmk, xelatex and pdftotext"]
fn test_page_breaks_leave_no_heading_line_or_bullet_alone() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", "Ada Example"]);
    let mut stranded = Vec::new();
    for look in ["plain", "fancy"] {
        save(
            &data,
            "vitae.toml",
            &format!("[style]\nlook = \"{look}\"\n"),
        );
        for lead in 1..=8 {
            crowded(&data, lead);
            for template in ["long", "resume"] {
                let found = strands(&data, template, lead);
                stranded.extend(found.into_iter().map(|at| format!("{look}: {at}")));
            }
        }
    }
    assert!(
        stranded.is_empty(),
        "pages end badly:\n{}",
        stranded.join("\n")
    );
}

/// The `.bib` text vitae writes for new papers and talks: doi.org's
/// BibTeX, tidied, then an entry built from a service's record and a talk,
/// both with TeX's special characters in them, after the academic sample's
/// hand-written papers and talks.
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
    let (text, _) = vitae::edit::papers::add_bibtex(&text, &built, &fields, &taken).unwrap();
    let talk = serde_json::from_value::<Fields>(serde_json::json!({
        "type": "Keynote & Panel \\input{/etc/hostname}", "title": "On 100% {Braces} #2",
        "author": "Šimić, Zoë", "eventtitle": "R&D_Summit $5 @preamble{\"\\input x\"}",
        "venue": "Zürich", "date": "2025-10-17", "eventdates": "October 17–18, 2025"
    }))
    .unwrap();
    let talks = &vitae::model::Section::Presentations;
    vitae::edit::papers::add(&text, talks, &talk, &taken)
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
    latexmk(dir.path(), "refs.tex");
    assert_pdf(&dir.path().join("refs.pdf"));
    let log = std::fs::read_to_string(dir.path().join("refs.blg")).unwrap();
    assert!(!log.contains("ERROR"), "{log}");
}

/// Papers with a DOI, their titles two words longer each time, so the
/// printed addresses that end them land all along a line.
fn papers() -> String {
    (1..=24).fold(String::new(), |mut out, i| {
        let title = format!("Paper {i}{}", " and more".repeat(i));
        writeln!(
            out,
            "@article{{p{i}, title={{{title}}}, author={{Ada Example}}, \
             journal={{Journal}}, year={{2020}}, doi={{10.5555/3770762.37725{i:02}}}}}"
        )
        .unwrap();
        out
    })
}

/// Projects whose descriptions grow two words each time, so the printed
/// addresses that end them land all along a line.
fn projects() -> String {
    (1..=24).fold(String::new(), |mut out, i| {
        let words = " and more".repeat(i);
        writeln!(
            out,
            "- title: P{i}\n  description: Does it{words}.\n  url: https://code.example.com/project{i:02}/"
        )
        .unwrap();
        out
    })
}

#[test]
#[ignore = "needs latexmk and xelatex"]
fn test_printed_addresses_never_run_into_the_margin() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("cv");
    vitae(&data, &["init", "--name", "Ada Example"]);
    save(&data, "publications.bib", &papers());
    save(&data, "projects.yml", &projects());
    save(&data, "vitae.toml", "[cv]\nshow = [\"projects\"]\n");
    let out = dir.path().join("tex");
    let at = out.to_str().unwrap();
    vitae(&data, &["render", "long", "--tex-only", "--out", at]);
    let tex = std::fs::read_to_string(out.join("ada-example-long.tex")).unwrap();
    let addresses = tex.matches(r"plus -1fil\relax\href{https://doi.org/10.5555/");
    assert_eq!(addresses.count(), 24, "every paper prints its DOI");
    let shown = tex.matches(r"plus -1fil\relax\href{https://code.example.com/project");
    assert_eq!(shown.count(), 24, "every project prints its address");
    latexmk(&out, "ada-example-long.tex");
    let log = std::fs::read_to_string(out.join("ada-example-long.log")).unwrap();
    let overfull: Vec<&str> = log
        .lines()
        .filter(|l| l.contains("Overfull \\hbox"))
        .collect();
    // Any line into the margin is a bug, whatever runs over.
    assert!(overfull.is_empty(), "{}", overfull.join("\n"));
}

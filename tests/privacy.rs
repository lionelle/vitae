//! `private.yml` stays private: its values reach a rendered CV only with
//! `--contact`, and never reach `vitae export`, `vitae list` or any other
//! output. The folder is the academic sample with sentinel contact details.

use std::path::{Path, PathBuf};

mod common;

/// Contact details no other file contains.
const SENTINELS: [&str; 3] = [
    "PHONE-SENTINEL-4242",
    "email-sentinel@nowhere.invalid",
    "ADDRESS-SENTINEL-LINE",
];

/// A copy of the academic sample whose `private.yml` holds the sentinels.
fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy(&common::project("samples/academic"), dir.path());
    let [phone, email, address] = SENTINELS;
    let private = format!("phone: {phone}\nemail: {email}\naddress:\n- {address}\n");
    std::fs::write(dir.path().join("private.yml"), private).unwrap();
    dir
}

/// Copies the data files of `from` into `to`, recursively.
fn copy(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if name == "out" || name == ".schema" || name == ".vitae.lock" {
            continue;
        }
        let target = to.join(name);
        if path.is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// Runs `vitae --data <data> args…`, expecting success; returns stdout and
/// stderr together.
fn vitae(data: &Path, args: &[&str]) -> String {
    let out = common::succeed(data, args);
    let (stdout, stderr) = (&out.stdout, &out.stderr);
    format!(
        "{}{}",
        String::from_utf8_lossy(stdout),
        String::from_utf8_lossy(stderr)
    )
}

/// Fails naming the sentinel when `text` (from `what`) holds any.
fn assert_private(text: &str, what: &str) {
    for sentinel in SENTINELS {
        assert!(!text.contains(sentinel), "{sentinel} leaked into {what}");
    }
}

/// The text formats a render writes, so their content can be searched.
const FORMATS: [&str; 2] = ["tex", "html"];

/// Text that is in the data but marked to stay off the website.
const HIDDEN: [&str; 5] = [
    "NOTE-SENTINEL",
    "HIDDEN-COURSE-SENTINEL",
    "REVIEW-SENTINEL",
    "HIDDEN-SECTION-SENTINEL",
    "HIDDEN-PROJECT-SENTINEL",
];

/// Adds one of each kind of thing the export leaves out to the folder.
fn hide_things(data: &Path) {
    let [note, course, review, section, project] = HIDDEN;
    let service = std::fs::read_to_string(data.join("service.yml")).unwrap();
    let service = service.replacen(
        "  roles:\n",
        &format!("  roles:\n  - {{name: Board, level: U, start: 2020, notes: [{note}]}}\n"),
        1,
    );
    std::fs::write(data.join("service.yml"), service).unwrap();
    let teaching = std::fs::read_to_string(data.join("teaching.yml")).unwrap();
    let course = format!("- {{title: {course}, school: U, site: false}}\n");
    std::fs::write(data.join("teaching.yml"), teaching + &course).unwrap();
    let bib = std::fs::read_to_string(data.join("publications.bib")).unwrap();
    let paper = format!(
        "\n@misc{{todo, title={{{review}}}, author={{A B}}, year={{2025}}, cvreview={{true}}}}\n"
    );
    std::fs::write(data.join("publications.bib"), bib + &paper).unwrap();
    let hidden =
        format!("title: {section}\nlayout: list\nsite: false\nentries:\n- title: {section}\n");
    std::fs::write(data.join("sections/hidden.yml"), hidden).unwrap();
    let projects = std::fs::read_to_string(data.join("projects.yml")).unwrap();
    let project = format!("- {{title: {project}, site: false}}\n");
    std::fs::write(data.join("projects.yml"), projects + &project).unwrap();
}

#[test]
fn test_export_leaves_out_everything_marked_off_the_website() {
    let dir = folder();
    hide_things(dir.path());
    let export = vitae(dir.path(), &["export"]);
    for hidden in HIDDEN {
        assert!(!export.contains(hidden), "{hidden} reached the export");
    }
    for (hidden, section) in
        HIDDEN
            .iter()
            .zip(["service", "teaching", "publications", "hidden", "projects"])
    {
        let list = vitae(dir.path(), &["list", section, "--json"]);
        assert!(
            list.contains(hidden),
            "{hidden} is not in the data to leave out"
        );
    }
}

/// Every text file under `dir`, each with its path.
fn texts(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(texts(&path));
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            found.push((path, text));
        }
    }
    found
}

#[test]
fn test_site_holds_no_private_detail_and_nothing_marked_off_the_website() {
    let dir = folder();
    hide_things(dir.path());
    let site = dir.path().join("out-site");
    let out = site.to_str().unwrap();
    vitae(dir.path(), &["site", "build", "--no-pdf", "--out", out]);
    let pages = texts(&site);
    assert!(pages.len() > 5, "{pages:?}");
    for (path, text) in &pages {
        assert_private(text, &path.display().to_string());
        for hidden in HIDDEN {
            assert!(
                !text.contains(hidden),
                "{hidden} reached {}",
                path.display()
            );
        }
    }
}

#[test]
fn test_export_and_list_never_hold_private_details() {
    let dir = folder();
    assert_private(&vitae(dir.path(), &["export"]), "export");
    let file = dir.path().join("site.json");
    vitae(dir.path(), &["export", "--to", file.to_str().unwrap()]);
    assert_private(&std::fs::read_to_string(&file).unwrap(), "export --to");
    for section in [
        "",
        "education",
        "employment",
        "teaching",
        "publications",
        "talks",
    ] {
        let args: Vec<&str> = ["list", section, "--json"]
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect();
        assert_private(&vitae(dir.path(), &args), "list");
    }
    assert_private(&vitae(dir.path(), &["check"]), "check");
}

/// The file `vitae render <template> --format <format> [extra]` writes
/// (TeX or HTML), as text.
fn rendered(data: &Path, template: &str, format: &str, extra: &[&str]) -> String {
    let out_dir: PathBuf = data.join("out-rendered");
    let mut args = vec![
        "render",
        template,
        "--format",
        format,
        "--out",
        out_dir.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    let printed = vitae(data, &args);
    let path = printed.trim().strip_prefix("Wrote ").unwrap().to_owned();
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn test_render_holds_contact_details_only_with_contact() {
    let dir = folder();
    for look in ["plain", "fancy"] {
        let settings = format!("[style]\nlook = \"{look}\"\n");
        std::fs::write(dir.path().join("vitae.toml"), settings).unwrap();
        for (template, format) in ["long", "short", "resume"]
            .into_iter()
            .flat_map(|t| FORMATS.map(|format| (t, format)))
        {
            let what = format!("{template} as {format} ({look})");
            assert_private(&rendered(dir.path(), template, format, &[]), &what);
            let with = rendered(dir.path(), template, format, &["--contact"]);
            let [phone, ..] = SENTINELS;
            assert!(
                with.contains(phone),
                "--contact left the phone out of {what}"
            );
        }
    }
}

#[test]
fn test_render_style_and_form_flags_hold_no_contact_details() {
    let dir = folder();
    let flags = [
        "--look",
        "fancy",
        "--palette",
        "crimson",
        "--form",
        "resume",
    ];
    for template in ["long", "short", "resume"] {
        for format in FORMATS {
            let what = format!("{template} as {format}");
            assert_private(&rendered(dir.path(), template, format, &flags), &what);
        }
    }
}

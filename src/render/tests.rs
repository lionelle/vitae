//! Tests for turning a data folder into TeX, and for privacy.

use super::*;
use crate::model::Private;

/// A data folder imported from the made-up fixture, with its store.
fn folder() -> (tempfile::TempDir, Store, Loaded) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/website");
    crate::init::init(&store, Some(&fixture), None).unwrap();
    let loaded = store.load().unwrap();
    (dir, store, loaded)
}

/// Options for `template`.
fn options(template: &str, contact: bool) -> Options {
    Options {
        template: template.into(),
        contact,
        out_dir: None,
        tex_only: true,
        year: 2026,
    }
}

#[test]
fn test_form_of_templates() {
    assert_eq!(form_of("long"), Form::Long);
    assert_eq!(form_of("short"), Form::Short);
    assert_eq!(form_of("resume"), Form::Resume);
    assert_eq!(form_of("mine"), Form::Long);
}

#[test]
fn test_to_tex_every_template_is_a_full_document() {
    let (_dir, store, loaded) = folder();
    for template in ["long", "short", "resume"] {
        let tex = to_tex(&store, &loaded, &options(template, false)).unwrap();
        assert!(
            tex.starts_with(r"\documentclass"),
            "{template}: {}",
            &tex[..80]
        );
        assert!(tex.trim_end().ends_with(r"\end{document}"), "{template}");
        assert!(tex.contains("Ada Example"), "{template}");
        assert!(!tex.contains("((("), "{template} left a delimiter");
    }
}

#[test]
fn test_to_tex_escapes_data_and_formats_citations() {
    let (_dir, store, loaded) = folder();
    let tex = to_tex(&store, &loaded, &options("long", false)).unwrap();
    assert!(tex.contains(r"Curricula \& Complexity"), "escaped title");
    assert!(tex.contains(r"\award{Best Paper, SIGCSE 2025}"));
    assert!(tex.contains(r"\textbf{Ada Example}"));
    assert!(tex.contains(r"\$2,000, Example Foundation"));
    assert!(
        tex.contains(r"\begin{itemize}"),
        "macro output is not escaped"
    );
}

#[test]
fn test_contact_details_appear_only_with_contact() {
    let (_dir, store, loaded) = folder();
    let private: Private = store.load_private().unwrap().unwrap();
    for template in ["long", "short", "resume"] {
        let without = to_tex(&store, &loaded, &options(template, false)).unwrap();
        for value in private.values() {
            assert!(
                !without.contains(&tex::escape(value)),
                "{template} leaked {value}"
            );
        }
        let with = to_tex(&store, &loaded, &options(template, true)).unwrap();
        assert!(with.contains("ada@example.com"), "{template} without email");
    }
}

#[test]
fn test_unknown_template_and_template_errors() {
    let (_dir, store, loaded) = folder();
    let err = to_tex(&store, &loaded, &options("fancy", false))
        .unwrap_err()
        .to_string();
    assert!(err.contains("no template `fancy`"), "{err}");
    std::fs::create_dir_all(store.path(TEMPLATE_DIR)).unwrap();
    std::fs::write(store.path("templates/broken.tex.j2"), "((* if *))").unwrap();
    let err = to_tex(&store, &loaded, &options("broken", false))
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("template:"), "{err}");
}

#[test]
fn test_user_template_sees_the_document() {
    let (_dir, store, loaded) = folder();
    std::fs::create_dir_all(store.path(TEMPLATE_DIR)).unwrap();
    std::fs::write(
        store.path("templates/names.tex.j2"),
        "((( doc.person.name ))) ((( doc.form )))",
    )
    .unwrap();
    assert_eq!(
        to_tex(&store, &loaded, &options("names", false)).unwrap(),
        "Ada Example long"
    );
}

#[test]
fn test_render_tex_only_writes_named_file() {
    let (dir, store, loaded) = folder();
    let out = dir.path().join("build");
    let written = render(
        &store,
        &loaded,
        &Options {
            out_dir: Some(out.clone()),
            ..options("short", false)
        },
    )
    .unwrap();
    assert_eq!(written, out.join("ada-example-short.tex"));
    assert!(written.exists());
    let default = render(&store, &loaded, &options("long", false)).unwrap();
    assert_eq!(default, store.path("out/ada-example-long.tex"));
}

#[test]
fn test_latex_errors_picks_marked_lines_or_the_tail() {
    let log = "This is XeTeX\n./cv.tex:12: Undefined control sequence.\n! Emergency stop.\nmore\n";
    assert_eq!(
        latex_errors(log),
        "./cv.tex:12: Undefined control sequence.\n! Emergency stop."
    );
    let plain = (1..=20)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let tail = latex_errors(&plain);
    assert!(
        tail.starts_with("line 9\n") && tail.ends_with("line 20"),
        "{tail}"
    );
    assert_eq!(latex_errors(""), "no log was written");
}

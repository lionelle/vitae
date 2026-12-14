//! Tests for turning a data folder into TeX, and for privacy.

use super::*;
use crate::model::Private;
use crate::style::Look;

/// A data folder imported from the made-up fixture, with its store.
fn folder() -> (tempfile::TempDir, Store, Loaded) {
    let (dir, store) = crate::testing::imported();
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
    // The papers' list keeps two on each side of a page break too.
    assert!(tex.contains(r"\csname @itempenalty\endcsname=10000 \item["));
}

#[test]
fn test_contact_details_appear_only_with_contact() {
    let (_dir, store, mut loaded) = folder();
    let private: Private = store.load_private().unwrap().unwrap();
    for look in [Look::Plain, Look::Fancy] {
        loaded.settings.style.look = look;
        for template in ["long", "short", "resume"] {
            let without = to_tex(&store, &loaded, &options(template, false)).unwrap();
            for value in private.values() {
                let leaked = without.contains(&tex::escape(value));
                assert!(!leaked, "{template} ({look:?}) leaked {value}");
            }
            let with = to_tex(&store, &loaded, &options(template, true)).unwrap();
            assert!(with.contains("ada@example.com"), "{template} without email");
        }
    }
}

/// The plain look's section title, as it was before styles.
const PLAIN_TITLE: &str = r"\titleformat{\section}{\color{accent}\bfseries\large}{}{0pt}{\MakeUppercase}[{\vspace{-0.2em}\color{accent}\nobreak\titlerule[0.6pt]}]";

#[test]
fn test_to_tex_plain_look_is_unchanged_and_takes_a_palette() {
    let (_dir, store, mut loaded) = folder();
    let plain = to_tex(&store, &loaded, &options("long", true)).unwrap();
    assert!(plain.contains(PLAIN_TITLE));
    assert!(plain.contains(r"\definecolor{accent}{HTML}{1F2A33}"));
    for fancy_only in [r"\band{", "colortbl", "shipout/background"] {
        assert!(!plain.contains(fancy_only), "{fancy_only}");
    }
    loaded.settings.style.palette = crate::style::Palette::Crimson;
    let red = to_tex(&store, &loaded, &options("long", true)).unwrap();
    assert!(red.contains(PLAIN_TITLE) && !red.contains(r"\band{"));
    assert!(red.contains(r"\definecolor{accent}{HTML}{7A1F2B}"));
}

#[test]
fn test_to_tex_fancy_look_draws_the_band_in_the_chosen_colours() {
    let (_dir, store, mut loaded) = folder();
    let style = "look = \"fancy\"\npalette = \"crimson\"\n[colors]\naccent = \"123456\"\n";
    loaded.settings.style = toml::from_str(style).unwrap();
    for template in ["long", "short", "resume"] {
        let tex = to_tex(&store, &loaded, &options(template, true)).unwrap();
        assert!(
            tex.contains(r"\definecolor{namebg}{HTML}{7A1F2B}"),
            "{template}"
        );
        assert!(
            tex.contains(r"\definecolor{accent}{HTML}{123456}"),
            "{template}"
        );
        let start = tex.find(r"\band{").unwrap();
        let band = &tex[start..tex.find(r"\section{").unwrap()];
        assert!(
            band.contains("ada@example.com"),
            "{template}: no email in the band"
        );
    }
}

#[test]
fn test_unknown_template_and_template_errors() {
    let (_dir, store, loaded) = folder();
    let err = to_tex(&store, &loaded, &options("fancy", false))
        .unwrap_err()
        .to_string();
    assert!(err.contains("no template `fancy`; templates are:"), "{err}");
    std::fs::create_dir_all(store.path(TEMPLATE_DIR)).unwrap();
    std::fs::write(store.path("templates/broken.tex.j2"), "((* if *))").unwrap();
    let err = to_tex(&store, &loaded, &options("broken", false))
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("templates/broken.tex.j2:"), "{err}");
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
        latex_errors(log, ""),
        "./cv.tex:12: Undefined control sequence.\n! Emergency stop."
    );
    let plain = (1..=20)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let tail = latex_errors(&plain, "ignored");
    assert!(
        tail.starts_with("line 9\n") && tail.ends_with("line 20"),
        "{tail}"
    );
    assert_eq!(latex_errors("", ""), "no log was written");
}

#[test]
fn test_to_tex_rejects_template_paths() {
    let (_dir, store, loaded) = folder();
    for name in ["../x", "/tmp/x", "a/b", "Long"] {
        let err = to_tex(&store, &loaded, &options(name, false))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("not a section name") || err.contains("template"),
            "{name}: {err}"
        );
    }
}

#[test]
fn test_to_tex_unreadable_override_is_not_reported_missing() {
    let (_dir, store, loaded) = folder();
    std::fs::create_dir_all(store.path("templates/long.tex.j2")).unwrap();
    let err = to_tex(&store, &loaded, &options("long", false))
        .unwrap_err()
        .to_string();
    assert!(
        !err.contains("no template") && err.contains("long.tex.j2"),
        "{err}"
    );
}

#[test]
fn test_to_tex_contact_without_private_file_is_an_error() {
    let (_dir, store, loaded) = folder();
    std::fs::remove_file(store.path("private.yml")).unwrap();
    let err = to_tex(&store, &loaded, &options("long", true))
        .unwrap_err()
        .to_string();
    assert!(err.contains("need a private.yml"), "{err}");
}

#[test]
fn test_to_tex_bracket_at_item_start_is_not_a_label() {
    let (_dir, store, mut loaded) = folder();
    loaded.cv.employment[0].bullets = vec!["[Remote] Led a team".into()];
    let tex = to_tex(&store, &loaded, &options("long", false)).unwrap();
    assert!(
        tex.contains(r"\item {[}Remote{]} Led a team"),
        "brackets braced"
    );
}

#[test]
fn test_to_tex_teaching_topics_without_summary() {
    let (_dir, store, mut loaded) = folder();
    loaded.cv.profile.teaching_summary = None;
    let tex = to_tex(&store, &loaded, &options("long", false)).unwrap();
    assert!(tex.contains(r"\textbf{Teaching topics:} Programming"));
}

#[test]
fn test_to_tex_header_urls_use_url_escaping() {
    let (_dir, store, mut loaded) = folder();
    loaded.cv.profile.website = Some("https://example.edu/~ada_e".into());
    let tex = to_tex(&store, &loaded, &options("long", false)).unwrap();
    assert!(
        tex.contains(r"\href{https://example.edu/~ada_e}{example.edu/\textasciitilde{}ada\_e}"),
        "url"
    );
}

/// One section of each layout, all holding the same entry, for the long CV
/// and the résumé.
fn every_layout() -> Vec<crate::model::CustomSection> {
    use crate::model::custom::{CustomEntry, CustomSection, Layout};
    let entry = CustomEntry {
        label: Some("Languages".into()),
        items: vec!["Rust".into(), "C".into()],
        title: Some("Mentor & Lead".into()),
        org: Some("ACM".into()),
        date: Some(crate::date::Date::Year(2012)),
        ..CustomEntry::default()
    };
    let layouts = [
        ("a", Layout::Categories),
        ("b", Layout::List),
        ("c", Layout::Dated),
    ];
    layouts
        .into_iter()
        .map(|(name, layout)| CustomSection {
            name: name.into(),
            title: name.to_uppercase(),
            layout,
            forms: vec![Form::Long, Form::Resume],
            after: None,
            site: true,
            entries: vec![entry.clone()],
        })
        .collect()
}

#[test]
fn test_to_tex_renders_every_custom_layout() {
    let (_dir, store, mut loaded) = folder();
    loaded.cv.custom = every_layout();
    let long = to_tex(&store, &loaded, &options("long", false)).unwrap();
    assert!(long.contains(r"\textbf{Languages:} Rust, C"), "categories");
    assert!(long.contains(r"\entry{Mentor \& Lead, ACM}{2012}"), "list");
    assert!(
        long.contains(r"\entry{\textbf{Mentor \& Lead}\newline ACM}{2012}"),
        "dated"
    );
    let resume = to_tex(&store, &loaded, &options("resume", false)).unwrap();
    assert!(
        resume.contains(r"\entry{Mentor \& Lead \textemdash{} ACM}{2012}"),
        "resume list"
    );
}

#[test]
fn test_render_file_name_keeps_the_whole_name() {
    let (dir, store, mut loaded) = folder();
    loaded.cv.profile.name = "Mary Anne de la Cruz".into();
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
    assert_eq!(written, out.join("mary-anne-de-la-cruz-short.tex"));
}

#[test]
fn test_build_pdf_missing_program_says_not_installed() {
    let err = build_pdf("vitae-no-such-latexmk", "")
        .unwrap_err()
        .to_string();
    assert!(err.contains("not installed"), "{err}");
}

#[test]
fn test_latex_errors_falls_back_to_stderr() {
    assert_eq!(
        latex_errors("", "Latexmk: could not find xelatex\n"),
        "Latexmk: could not find xelatex"
    );
}

#[test]
fn test_keep_tex_writes_the_source_for_external_errors_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cv.tex");
    let err = keep_tex(
        Error::External {
            tool: "latexmk".into(),
            message: "x".into(),
        },
        &path,
        "TEX",
        false,
    );
    assert!(err.to_string().contains("line numbers refer to"), "{err}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "TEX");
    let other = keep_tex(
        Error::Usage("u".into()),
        &dir.path().join("other.tex"),
        "TEX",
        false,
    );
    assert_eq!(other.to_string(), "u");
}

/// The permission bits of `path`.
#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn test_render_with_contact_writes_owner_only_files() {
    let (dir, store, loaded) = folder();
    let written = render(&store, &loaded, &options("long", true)).unwrap();
    assert_eq!(written, store.path("out/ada-example-long-contact.tex"));
    assert_eq!(mode(&written), 0o600);
    let kept = dir.path().join("kept.tex");
    let failed = Error::External {
        tool: "latexmk".into(),
        message: "x".into(),
    };
    keep_tex(failed, &kept, "TEX", true);
    assert_eq!(mode(&kept), 0o600);
}

#[test]
fn test_is_error_line_catches_package_errors() {
    let cases = [
        ("! Emergency stop.", true),
        ("./cv.tex:12: Undefined control sequence.", true),
        (
            "/usr/share/texlive/fontspec.sty:331: Font \\TU/lmr/m/n/10 not loadable",
            true,
        ),
        ("Package hyperref Warning: Token not allowed", false),
        ("(./cv.aux)", false),
        ("Output written on cv.pdf (2 pages).", false),
        ("time: 12:30: noon", false),
    ];
    for (line, expected) in cases {
        assert_eq!(is_error_line(line), expected, "{line}");
    }
}

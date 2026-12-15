//! Tests for turning a data folder into TeX or HTML, and for privacy.

use super::*;
use crate::date::Date;
use crate::model::Private;
use crate::style::{ColorChoices, Look, Palette, StyleOverride};

/// Options for `template`, as TeX in 2026.
fn options(template: &str, contact: bool) -> Options {
    Options {
        year: 2026,
        ..Options::new(template, Format::Tex, contact)
    }
}

/// Options for `template`, as one web page in 2026.
fn html_options(template: &str) -> Options {
    Options {
        format: Format::Html,
        ..options(template, false)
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
fn test_to_source_every_template_is_a_full_document() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for template in ["long", "short", "resume"] {
        let tex = to_source(&store, &loaded, &options(template, false)).unwrap();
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
fn test_to_source_escapes_data_and_formats_citations() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(tex.contains(r"Curricula \& Complexity"), "escaped title");
    assert!(tex.contains(r"\award{Best Paper, SIGCSE 2025}"));
    assert!(
        !tex.contains(r"\textbf{Ada Example}"),
        "bold only when asked"
    );
    loaded.settings.cv.self_names = vec!["Ada Example".into()];
    let bold = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(bold.contains(r"\textbf{Ada Example}"));
    assert!(tex.contains(r"\$2,000, Example Foundation"));
    assert!(
        tex.contains(r"\begin{itemize}"),
        "macro output is not escaped"
    );
    // The papers' list keeps two on each side of a page break too.
    assert!(tex.contains(r"\csname @itempenalty\endcsname=10000 \item["));
}

#[test]
fn test_to_source_links_news_titles_when_shown() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let yaml = "- title: 100% & more\n  url: https://example.org/a_b#top\n  source: Weekly\n  date: 2025\n";
    loaded.cv.news = serde_norway::from_str(yaml).unwrap();
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(!tex.contains("In the News"), "news is left out by default");
    loaded.settings.cv.show = vec!["news".into()];
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(tex.contains(r"\section{In the News}"));
    let link = tex.find(r"\href{https://example.org/a").unwrap();
    assert!(
        tex[link..].starts_with(r"\href{https://example.org/a_b\#top}{100\% \& more}\newline"),
        "{}",
        &tex[link..link + 80]
    );
}

#[test]
fn test_to_source_links_user_defined_entries_in_every_layout() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    for layout in ["categories", "list", "dated"] {
        let yaml = format!(
            "title: T\nlayout: {layout}\nforms: [long, resume]\nentries:\n\
             - {{label: L, items: [x], title: Name, date: 2020, url: 'https://example.org/{layout}/'}}\n\
             - {{label: K, items: [y], title: Path, date: 2020, url: /on/the/site/}}\n"
        );
        let mut section: crate::model::CustomSection = serde_norway::from_str(&yaml).unwrap();
        section.name = format!("s-{layout}");
        loaded.cv.custom.push(section);
    }
    for template in ["long", "resume"] {
        let tex = to_source(&store, &loaded, &options(template, false)).unwrap();
        for layout in ["categories", "list", "dated"] {
            let link = format!(r"\href{{https://example.org/{layout}/}}{{");
            assert!(tex.contains(&link), "{template}: {layout}");
        }
        assert!(
            !tex.contains("/on/the/site/"),
            "{template}: a site path is no link"
        );
    }
}

#[test]
fn test_to_source_prints_projects_when_shown() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let yaml = "- title: Q & A Tool\n  description: 50% faster.\n  url: https://example.org/q?a=1&b=2\n  role: lead\n  start: 2021\n";
    loaded.cv.projects = serde_norway::from_str(yaml).unwrap();
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(!tex.contains(r"\section{Projects}"), "left out by default");
    loaded.settings.cv.show = vec!["projects".into()];
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    let expected = r"\entry{\textbf{\href{https://example.org/q?a=1\&b=2}{Q \& A Tool}}\newline lead}{2021 – Current}";
    assert!(
        tex.contains(r"\section{Projects}") && tex.contains(expected),
        "{tex}"
    );
    assert!(tex.contains(r"{\small 50\% faster.\par}"));
}

#[test]
fn test_to_source_html_every_template_is_a_whole_page() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for template in ["long", "short", "resume"] {
        let html = to_source(&store, &loaded, &html_options(template)).unwrap();
        assert!(html.starts_with("<!doctype html>"), "{template}");
        assert!(html.trim_end().ends_with("</html>"), "{template}");
        assert!(html.contains("<h1>Ada Example"), "{template}");
        assert!(!html.contains("{{") && !html.contains("{%"), "{template}");
    }
    let long = to_source(&store, &loaded, &html_options("long")).unwrap();
    for part in [
        "<h2>Publications</h2>",
        r#"<ol class="pubs" reversed>"#,
        r#"<li value="4">"#,
        r#"<span class="award">"#,
        "<h2>Employment History</h2>",
        r#"<body class="look-plain">"#,
    ] {
        assert!(long.contains(part), "{part} missing");
    }
}

#[test]
fn test_to_source_html_escapes_hostile_data() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let hostile = r#"<script>alert("x")</script>"#;
    loaded.cv.employment[0].title = hostile.into();
    loaded.cv.projects = serde_norway::from_str(&format!(
        "- title: '{hostile}'\n  url: 'javascript:alert(1)'\n- title: Ok\n  url: /p/\n"
    ))
    .unwrap();
    loaded.settings.cv.show = vec!["projects".into()];
    let html = to_source(&store, &loaded, &html_options("long")).unwrap();
    assert!(
        !html.contains("<script>") && !html.contains("javascript:"),
        "{html}"
    );
    assert!(html.contains("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"));
    assert!(
        html.contains(r#"href="/p/""#),
        "a web page links site paths"
    );
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(!tex.contains("/p/") && tex.contains("Ok"), "a PDF does not");
}

#[test]
fn test_to_source_html_renders_every_custom_layout() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.custom = every_layout();
    for template in ["long", "resume"] {
        let html = to_source(&store, &loaded, &html_options(template)).unwrap();
        let parts = [
            "<p><strong>Languages:</strong> Rust, C</p>",
            r#"<div class="what">Mentor &amp; Lead, <span class="label">ACM</span></div>"#,
            r#"<div class="what"><strong>Mentor &amp; Lead</strong><span class="place">ACM</span></div>"#,
            r#"<div class="when">2012</div>"#,
        ];
        for part in parts {
            assert!(html.contains(part), "{template}: {part} missing");
        }
    }
}

#[test]
fn test_to_source_html_shows_each_section_kind() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.news = serde_norway::from_str(
        "- title: On TV\n  url: https://example.org/tv/\n  source: Weekly\n  date: 2025\n  tag: profile\n",
    )
    .unwrap();
    loaded.cv.projects = serde_norway::from_str(
        "- title: Tool\n  description: Does it.\n  url: https://example.org/t/\n  role: lead\n  start: 2021\n",
    )
    .unwrap();
    loaded.settings.cv.show = vec!["news".into(), "projects".into()];
    let long = to_source(&store, &loaded, &html_options("long")).unwrap();
    for part in [
        r#"<a href="https://example.org/tv/">On TV</a><span class="place">Weekly (profile)</span>"#,
        r#"<strong><a href="https://example.org/t/">Tool</a></strong><span class="place">lead</span>"#,
        r#"<p class="details">Does it.</p>"#,
        "<h3>Example University</h3>",
        r#"<p class="note">My role does not include primary advising.</p>"#,
        r#"<div class="when">2021 – Current</div>"#,
    ] {
        assert!(long.contains(part), "{part} missing");
    }
}

#[test]
fn test_to_source_html_short_cv_lists_a_school_on_one_line() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let short = to_source(&store, &loaded, &html_options("short")).unwrap();
    let teaching = short
        .split(r#"<section class="cv-teaching">"#)
        .nth(1)
        .unwrap();
    let teaching = teaching.split("</section>").next().unwrap();
    assert!(
        teaching.contains("<p><strong>Example University:</strong> "),
        "{teaching}"
    );
    assert!(!teaching.contains("<h3>"), "one line a school: {teaching}");
}

#[test]
fn test_to_source_html_takes_the_style() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let fancy = Options {
        style: StyleOverride {
            look: Some(Look::Fancy),
            palette: Some(Palette::Crimson),
            colors: ColorChoices::default(),
        },
        ..html_options("long")
    };
    let html = to_source(&store, &loaded, &fancy).unwrap();
    let accent = Palette::Crimson.colors().accent;
    assert!(html.contains(r#"<body class="look-fancy">"#));
    assert!(
        html.contains(&format!("--accent: #{};", accent.as_str())),
        "{html}"
    );
}

#[test]
fn test_to_source_refuses_a_shared_piece_as_a_template() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for (name, format) in [
        ("layout", Format::Html),
        ("cv-sections", Format::Html),
        ("macros", Format::Tex),
    ] {
        let options = Options {
            format,
            ..options(name, false)
        };
        let err = to_source(&store, &loaded, &options)
            .unwrap_err()
            .to_string();
        assert!(err.contains("no template"), "{name}: {err}");
    }
}

#[test]
fn test_contact_details_appear_only_with_contact() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let private: Private = store.load_private().unwrap().unwrap();
    for look in [Look::Plain, Look::Fancy] {
        loaded.settings.style.look = look;
        for template in ["long", "short", "resume"] {
            let without = to_source(&store, &loaded, &options(template, false)).unwrap();
            for value in private.values() {
                let leaked = without.contains(&tex::escape(value));
                assert!(!leaked, "{template} ({look:?}) leaked {value}");
            }
            let with = to_source(&store, &loaded, &options(template, true)).unwrap();
            assert!(with.contains("ada@example.com"), "{template} without email");
        }
    }
}

/// The plain look's section title, as it was before styles.
const PLAIN_TITLE: &str = r"\titleformat{\section}{\color{accent}\bfseries\large}{}{0pt}{\MakeUppercase}[{\vspace{-0.2em}\color{accent}\nobreak\titlerule[0.6pt]}]";

#[test]
fn test_to_source_plain_look_is_unchanged_and_takes_a_palette() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let plain = to_source(&store, &loaded, &options("long", true)).unwrap();
    assert!(plain.contains(PLAIN_TITLE));
    assert!(plain.contains(r"\definecolor{accent}{HTML}{1F2A33}"));
    for fancy_only in [r"\band{", "colortbl", "shipout/background"] {
        assert!(!plain.contains(fancy_only), "{fancy_only}");
    }
    loaded.settings.style.palette = crate::style::Palette::Crimson;
    let red = to_source(&store, &loaded, &options("long", true)).unwrap();
    assert!(red.contains(PLAIN_TITLE) && !red.contains(r"\band{"));
    assert!(red.contains(r"\definecolor{accent}{HTML}{7A1F2B}"));
}

#[test]
fn test_to_source_fancy_look_draws_the_band_in_the_chosen_colours() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let style = "look = \"fancy\"\npalette = \"crimson\"\n[colors]\naccent = \"123456\"\n";
    loaded.settings.style = toml::from_str(style).unwrap();
    for template in ["long", "short", "resume"] {
        let tex = to_source(&store, &loaded, &options(template, true)).unwrap();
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
    let (_dir, store, loaded) = crate::testing::loaded();
    let err = to_source(&store, &loaded, &options("fancy", false))
        .unwrap_err()
        .to_string();
    assert!(err.contains("no template `fancy`; templates are:"), "{err}");
    std::fs::create_dir_all(store.path(TEMPLATE_DIR)).unwrap();
    std::fs::write(store.path("templates/broken.tex.j2"), "((* if *))").unwrap();
    let err = to_source(&store, &loaded, &options("broken", false))
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("templates/broken.tex.j2:"), "{err}");
}

#[test]
fn test_user_template_sees_the_document() {
    let (_dir, store, loaded) = crate::testing::loaded();
    std::fs::create_dir_all(store.path(TEMPLATE_DIR)).unwrap();
    std::fs::write(
        store.path("templates/names.tex.j2"),
        "((( doc.person.name ))) ((( doc.form )))",
    )
    .unwrap();
    assert_eq!(
        to_source(&store, &loaded, &options("names", false)).unwrap(),
        "Ada Example long"
    );
}

#[test]
fn test_render_tex_only_writes_named_file() {
    let (dir, store, loaded) = crate::testing::loaded();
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
fn test_to_source_rejects_template_paths() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for name in ["../x", "/tmp/x", "a/b", "Long"] {
        let err = to_source(&store, &loaded, &options(name, false))
            .unwrap_err()
            .to_string();
        assert!(err.contains("is not a template name"), "{name}: {err}");
    }
}

#[test]
fn test_to_source_unreadable_override_is_not_reported_missing() {
    let (_dir, store, loaded) = crate::testing::loaded();
    std::fs::create_dir_all(store.path("templates/long.tex.j2")).unwrap();
    let err = to_source(&store, &loaded, &options("long", false))
        .unwrap_err()
        .to_string();
    assert!(
        !err.contains("no template") && err.contains("long.tex.j2"),
        "{err}"
    );
}

#[test]
fn test_to_source_contact_without_private_file_is_an_error() {
    let (_dir, store, loaded) = crate::testing::loaded();
    std::fs::remove_file(store.path("private.yml")).unwrap();
    let err = to_source(&store, &loaded, &options("long", true))
        .unwrap_err()
        .to_string();
    assert!(err.contains("need a private.yml"), "{err}");
}

#[test]
fn test_to_source_bracket_at_item_start_is_not_a_label() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.employment[0].bullets = vec!["[Remote] Led a team".into()];
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(
        tex.contains(r"\item {[}Remote{]} Led a team"),
        "brackets braced"
    );
}

#[test]
fn test_to_source_teaching_topics_without_summary() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.profile.teaching_summary = None;
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(tex.contains(r"\textbf{Teaching topics:} Programming"));
}

#[test]
fn test_to_source_header_urls_use_url_escaping() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.profile.website = Some("https://example.edu/~ada_e".into());
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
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
fn test_to_source_renders_every_custom_layout() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.custom = every_layout();
    let long = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(long.contains(r"\textbf{Languages:} Rust, C"), "categories");
    assert!(long.contains(r"\entry{Mentor \& Lead, ACM}{2012}"), "list");
    assert!(
        long.contains(r"\entry{\textbf{Mentor \& Lead}\newline ACM}{2012}"),
        "dated"
    );
    let resume = to_source(&store, &loaded, &options("resume", false)).unwrap();
    assert!(
        resume.contains(r"\entry{Mentor \& Lead \textemdash{} ACM}{2012}"),
        "resume list"
    );
}

#[test]
fn test_render_file_name_keeps_the_whole_name() {
    let (dir, store, mut loaded) = crate::testing::loaded();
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
fn test_keep_source_writes_it_for_external_errors_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cv.tex");
    let err = keep_source(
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
    let other = keep_source(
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
    let (dir, store, loaded) = crate::testing::loaded();
    let written = render(&store, &loaded, &options("long", true)).unwrap();
    assert_eq!(written, store.path("out/ada-example-long-contact.tex"));
    assert_eq!(mode(&written), 0o600);
    let kept = dir.path().join("kept.tex");
    let failed = Error::External {
        tool: "latexmk".into(),
        message: "x".into(),
    };
    keep_source(failed, &kept, "TEX", true);
    assert_eq!(mode(&kept), 0o600);
}

#[cfg(unix)]
#[test]
fn test_render_with_contact_makes_an_older_readable_file_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, store, loaded) = crate::testing::loaded();
    let path = store.path("out/ada-example-long-contact.tex");
    let open = |path: &Path| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    };
    std::fs::create_dir_all(store.path("out")).unwrap();
    std::fs::write(&path, "older").unwrap();
    open(&path);
    render(&store, &loaded, &options("long", true)).unwrap();
    assert_eq!(mode(&path), 0o600, "replaced");
    open(&path);
    render(&store, &loaded, &options("long", true)).unwrap();
    assert_eq!(mode(&path), 0o600, "unchanged contents");
}

#[test]
fn test_to_source_refuses_a_template_named_like_a_contact_file() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let err = to_source(&store, &loaded, &options("long-contact", false)).unwrap_err();
    assert!(
        err.to_string()
            .contains("ends the names of files with contact details"),
        "{err}"
    );
}

#[test]
fn test_stem_names_every_choice_that_differs_from_the_usual() {
    let settings = crate::style::StyleSettings::default();
    let fancy = Some(Look::Fancy);
    let cases = [
        ("long", None, None, false, "long"),
        ("long", Some(Form::Long), None, false, "long"),
        ("long", Some(Form::Short), None, false, "long-short"),
        ("mine", Some(Form::Resume), None, false, "mine-resume"),
        ("resume", None, fancy, true, "resume-fancy-ink-contact"),
    ];
    for (template, form, look, contact, want) in cases {
        let style = StyleOverride {
            look,
            ..StyleOverride::default()
        };
        let options = Options {
            form,
            style,
            ..Options::new(template, Format::Pdf, contact)
        };
        let stem = options.stem("Ada Example", &settings);
        assert_eq!(stem, format!("ada-example-{want}"));
    }
}

#[test]
fn test_stem_names_the_period_and_sections_before_the_style() {
    let settings = crate::style::StyleSettings::default();
    let fancy = Some(Look::Fancy);
    let narrowed = Options {
        form: Some(Form::Short),
        style: StyleOverride {
            look: fancy,
            ..StyleOverride::default()
        },
        period: Period::year(2006),
        sections: vec!["publications".into(), "presentations".into()],
        ..Options::new("long", Format::Pdf, true)
    };
    let stem = narrowed.stem("Ada Example", &settings);
    let want = "ada-example-long-short-2006-publications-presentations-fancy-ink-contact";
    assert_eq!(stem, want);
}

#[test]
fn test_settled_names_sections_once_in_the_cv_order() {
    let (_dir, _store, loaded) = crate::testing::loaded();
    let asked = Options {
        sections: ["talks", "Publication", "service", "presentations"]
            .map(str::to_owned)
            .to_vec(),
        ..options("long", false)
    };
    let settled = asked.settled(&loaded.cv).unwrap();
    assert_eq!(
        settled.sections,
        ["publications", "presentations", "service"]
    );
    assert_eq!(settled.settled(&loaded.cv).unwrap(), settled);
    let unknown = Options {
        sections: vec!["hobbies".into()],
        ..options("long", false)
    };
    let err = unknown.settled(&loaded.cv).unwrap_err();
    assert!(err.to_string().contains("no section `hobbies`"), "{err}");
}

#[test]
fn test_render_a_period_and_sections_name_the_file_and_keep_only_them() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let options = Options {
        period: Period::year(2025),
        sections: vec!["papers".into(), "talks".into()],
        ..options("long", false)
    };
    let written = render(&store, &loaded, &options).unwrap();
    let want = store.path("out/ada-example-long-2025-publications-presentations.tex");
    assert_eq!(written, want);
    let tex = std::fs::read_to_string(&written).unwrap();
    assert!(tex.contains("Does Spacing Help"), "the 2025 paper");
    assert!(!tex.contains("Spacing in Practice"), "a 2026 talk");
    assert!(!tex.contains("Employment"), "a section not named");
}

#[test]
fn test_to_source_a_period_s_short_cv_counts_recent_years_back_from_it() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let short = |period| Options {
        period,
        year: 2040,
        ..options("short", false)
    };
    let now = to_source(&store, &loaded, &short(Period::default())).unwrap();
    assert!(!now.contains("A Journal Article"), "not recent in 2040");
    let then = to_source(&store, &loaded, &short(Period::year(2018))).unwrap();
    assert!(then.contains("A Journal Article"), "recent in 2018");
}

#[test]
fn test_render_takes_its_own_style_and_names_the_file_for_it() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let accent = [("accent".to_owned(), "123456".to_owned())];
    let options = Options {
        style: StyleOverride {
            look: Some(Look::Fancy),
            palette: Some(Palette::Forest),
            colors: ColorChoices::from_pairs(&accent).unwrap(),
        },
        ..options("long", false)
    };
    let tex = to_source(&store, &loaded, &options).unwrap();
    assert!(tex.contains(r"\band{"));
    assert!(tex.contains(r"\definecolor{namebg}{HTML}{1F3D2B}"));
    assert!(tex.contains(r"\definecolor{accent}{HTML}{123456}"));
    let written = render(&store, &loaded, &options).unwrap();
    let want = store.path("out/ada-example-long-fancy-forest-custom.tex");
    assert_eq!(written, want);
}

#[test]
fn test_to_source_gives_a_template_the_form_asked_for() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let short = Options {
        form: Some(Form::Short),
        ..options("long", false)
    };
    let tex = to_source(&store, &loaded, &short).unwrap();
    assert!(tex.contains("CV (short)"), "the footer names the form");
    let long = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(!long.contains("CV (short)"));
}

/// The section headings in `tex` with nothing under them.
fn bare_headings(tex: &str) -> Vec<String> {
    let lines: Vec<&str> = tex.lines().filter(|l| !l.trim().is_empty()).collect();
    let next_is_end = |next: &str| next.starts_with(r"\section{") || next == r"\end{document}";
    lines
        .windows(2)
        .filter(|pair| pair[0].starts_with(r"\section{") && next_is_end(pair[1]))
        .map(|pair| pair[0].to_owned())
        .collect()
}

#[test]
fn test_to_source_every_template_takes_every_form() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for template in markup::TEMPLATES {
        for form in Form::ALL {
            let options = Options {
                form: Some(form),
                ..options(template, false)
            };
            let tex = to_source(&store, &loaded, &options).unwrap();
            let bare = bare_headings(&tex);
            assert!(bare.is_empty(), "{template} as {}: {bare:?}", form.name());
        }
    }
}

#[test]
fn test_fires_hooks_not_for_contact_or_a_trial() {
    let plain = options("long", false);
    assert!(!plain.is_trial() && plain.fires_hooks());
    assert!(!options("long", true).fires_hooks());
    let own_form = Options {
        form: Some(Form::Long),
        ..options("long", false)
    };
    assert!(own_form.fires_hooks(), "a template's own form is no trial");
    let other_form = Options {
        form: Some(Form::Short),
        ..options("long", false)
    };
    let styled = Options {
        style: StyleOverride {
            palette: Some(Palette::Plum),
            ..StyleOverride::default()
        },
        ..options("long", false)
    };
    let period = Options {
        period: Period::year(2006),
        ..options("long", false)
    };
    let sections = Options {
        sections: vec!["talks".into()],
        ..options("long", false)
    };
    for trial in [other_form, styled, period, sections] {
        assert!(trial.is_trial() && !trial.fires_hooks(), "{trial:?}");
    }
}

#[test]
fn test_to_source_a_period_ending_later_counts_back_from_this_year() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let decades = Period::new(Some(Date::Year(2010)), Some(Date::Year(2040))).unwrap();
    let short = Options {
        year: 2018,
        period: decades,
        ..options("short", false)
    };
    let tex = to_source(&store, &loaded, &short).unwrap();
    assert!(tex.contains("A Journal Article"), "recent in 2018");
}

#[test]
fn test_render_refuses_a_public_file_named_like_a_contact_one() {
    let (dir, store) = crate::testing::imported();
    crate::testing::put(
        &store,
        "sections/contact.yml",
        "title: Contact\nlayout: list\n",
    );
    let loaded = store.load().unwrap();
    let named = Options {
        sections: vec!["contact".into()],
        ..options("long", false)
    };
    let err = render(&store, &loaded, &named).unwrap_err();
    assert!(matches!(err, Error::Usage(_)), "{err}");
    assert!(err.to_string().contains("contact details"), "{err}");
    assert!(!dir.path().join("out/ada-example-long-contact.tex").exists());
}

#[test]
fn test_to_source_refuses_sections_the_form_never_shows() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for (template, section, form) in [
        ("resume", "talks", "resume"),
        ("short", "advising", "short"),
        ("short", "grants", "short"),
        ("short", "certifications", "short"),
    ] {
        let named = Options {
            sections: vec![section.into()],
            ..options(template, false)
        };
        let err = to_source(&store, &loaded, &named).unwrap_err();
        let message = err.to_string();
        assert!(
            matches!(err, Error::Usage(_)),
            "{template} {section}: {err}"
        );
        assert!(
            message.starts_with(&format!("the {form} CV never shows")),
            "{message}"
        );
    }
    let long = Options {
        sections: vec!["certifications".into(), "grants".into()],
        ..options("long", false)
    };
    assert!(to_source(&store, &loaded, &long).is_ok());
}

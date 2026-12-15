//! Tests for turning a data folder into TeX, HTML or Markdown, and for
//! privacy.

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

/// Options for `template`, as Markdown in 2026.
fn md_options(template: &str, contact: bool) -> Options {
    Options {
        format: Format::Md,
        ..options(template, contact)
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
    let yaml = "- title: Q & A Tool\n  description: 50% faster.\n  url: https://example.org/q?a=1&b=2\n  role: lead\n  status: archived\n  start: 2021\n\
                - title: Bare\n  url: https://example.org/b/\n";
    loaded.cv.projects = serde_norway::from_str(yaml).unwrap();
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(!tex.contains(r"\section{Projects}"), "left out by default");
    loaded.settings.cv.show = vec!["projects".into()];
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    let expected = r"\entry{\textbf{\href{https://example.org/q?a=1\&b=2}{Q \& A Tool}}\newline lead · archived}{2021 – Current}";
    assert!(
        tex.contains(r"\section{Projects}") && tex.contains(expected),
        "{tex}"
    );
    let address = [
        r"{\small 50\% faster. ",
        super::tex::BREAK_BEFORE_ADDRESS,
        r"\href{https://example.org/q?a=1\&b=2}{example.org/q?a=1\&b=2}\par}",
    ]
    .concat();
    assert!(
        tex.contains(&address),
        "the address ends the description: {tex}"
    );
    let alone = r"{\small \href{https://example.org/b/}{example.org/b}\par}";
    assert!(tex.contains(alone), "a line of its own without one: {tex}");
    let printed = tex.matches(r"}{example.org/q?a=1\&b=2}").count();
    assert_eq!(printed, 1, "printed once: {tex}");
}

#[test]
fn test_to_source_html_prints_a_project_s_address_escaped_after_its_description() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.projects = serde_norway::from_str(
        "- title: Q\n  description: Does it.\n  url: https://example.org/q?a=1&b=2\n- title: Here\n  url: /here/\n\
         - title: Bare\n  url: https://example.org/b/\n",
    )
    .unwrap();
    loaded.settings.cv.show = vec!["projects".into()];
    let html = to_source(&store, &loaded, &html_options("long")).unwrap();
    let at = |part: &str| {
        html.find(part)
            .unwrap_or_else(|| panic!("{part} missing: {html}"))
    };
    let title = r#"<strong><a href="https://example.org/q?a=1&amp;b=2">Q</a></strong>"#;
    let described = r#"<p class="details">Does it. <a href="https://example.org/q?a=1&amp;b=2">example.org/q?a=1&amp;b=2</a></p>"#;
    assert!(at(title) < at(described), "{html}");
    let alone = r#"<p class="details"><a href="https://example.org/b/">example.org/b</a></p>"#;
    assert!(
        html.contains(alone),
        "a line of its own without one: {html}"
    );
    let printed = html.matches(">example.org/q?a=1&amp;b=2</a>").count();
    assert_eq!(printed, 1, "printed once: {html}");
    assert!(
        !html.contains(r#"<p class="details"><a href="/here/">"#),
        "a site path prints no address: {html}"
    );
}

#[test]
fn test_to_source_md_escapes_a_project_s_address() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.projects =
        serde_norway::from_str("- title: Q\n  url: https://www.example.edu/~ada_e/q*r/\n").unwrap();
    loaded.settings.cv.show = vec!["projects".into()];
    let md = to_source(&store, &loaded, &md_options("long", false)).unwrap();
    let address = r"    - [www\.example.edu/\~ada\_e/q\*r](https://www.example.edu/~ada_e/q*r/)";
    assert!(md.contains(address), "{md}");
}

#[test]
fn test_to_source_md_prints_a_project_s_address_after_its_description() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.projects = serde_norway::from_str(
        "- title: Tool\n  description: Does it.\n  url: https://example.org/t/\n  role: lead\n- title: Here\n  url: /here/\n\
         - title: Bare\n  url: https://example.org/b/\n",
    )
    .unwrap();
    loaded.settings.cv.show = vec!["projects".into()];
    let md = to_source(&store, &loaded, &md_options("long", false)).unwrap();
    let expected = "- **[Tool](https://example.org/t/)**, lead\n    - Does it. [example.org/t](https://example.org/t/)\n\
                    - **Here**\n\
                    - **[Bare](https://example.org/b/)**\n    - [example.org/b](https://example.org/b/)\n";
    assert!(md.contains(expected), "{md}");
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
        r#"<p class="details">Does it. <a href="https://example.org/t/">example.org/t</a></p>"#,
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
        ("resume", "talks", "résumé"),
        ("short", "advising", "short CV"),
        ("short", "grants", "short CV"),
        ("short", "certifications", "short CV"),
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
            message.starts_with(&format!("the {form} never shows")),
            "{message}"
        );
    }
    let long = Options {
        sections: vec!["certifications".into(), "grants".into()],
        ..options("long", false)
    };
    assert!(to_source(&store, &loaded, &long).is_ok());
}

#[test]
fn test_to_source_md_every_template_reads_as_markdown() {
    let (_dir, store, loaded) = crate::testing::loaded();
    for template in ["long", "short", "resume"] {
        let md = to_source(&store, &loaded, &md_options(template, false)).unwrap();
        assert!(
            md.starts_with("# Ada Example, Ph.D.\n\n"),
            "{template}: {md}"
        );
        assert!(md.contains("\n## "), "{template} has sections");
        assert!(
            !md.contains("{{") && !md.contains("{%"),
            "{template} left a tag"
        );
        assert!(!md.contains("\n\n\n"), "{template} has a double blank line");
        assert!(md.ends_with('\n') && !md.ends_with("\n\n"), "{template}");
    }
    let long = to_source(&store, &loaded, &md_options("long", false)).unwrap();
    assert!(
        long.contains(r"- \[3\] **Best Paper, SIGCSE 2025**."),
        "{long}"
    );
    assert!(long.contains("Curricula & Complexity"), "escaped title");
}

#[test]
fn test_to_source_md_escapes_hostile_data_and_links_only_web_addresses() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.employment[0].title = "<script>*x*</script>".into();
    loaded.cv.projects = serde_norway::from_str(
        "- title: '[a](javascript:alert(1))'\n  url: 'javascript:alert(1)'\n- title: Ok\n  url: /p/\n",
    )
    .unwrap();
    loaded.settings.cv.show = vec!["projects".into()];
    let md = to_source(&store, &loaded, &md_options("long", false)).unwrap();
    assert!(md.contains(r"&lt;script&gt;\*x\*&lt;/script&gt;"), "{md}");
    assert!(md.contains(r"**\[a\](javascript\:alert(1))**"), "{md}");
    let unescaped = md.replace(r"\]", "");
    assert!(
        !unescaped.contains("](javascript") && !md.contains("](/p/)"),
        "{md}"
    );
}

#[test]
fn test_render_md_writes_a_md_file_with_contact_only_when_asked() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let without = render(&store, &loaded, &md_options("resume", false)).unwrap();
    assert_eq!(without, store.path("out/ada-example-resume.md"));
    let text = std::fs::read_to_string(&without).unwrap();
    assert!(!text.contains("ada@example.com"), "{text}");
    let with = render(&store, &loaded, &md_options("resume", true)).unwrap();
    assert_eq!(with, store.path("out/ada-example-resume-contact.md"));
    let text = std::fs::read_to_string(&with).unwrap();
    assert!(
        text.contains("[ada@\u{2060}example.com](mailto:ada@example.com)"),
        "{text}"
    );
}

#[test]
fn test_to_source_md_renders_every_custom_layout() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.custom = every_layout();
    for template in ["long", "resume"] {
        let md = to_source(&store, &loaded, &md_options(template, false)).unwrap();
        for part in [
            "\n- **Languages:** Rust, C\n",
            "\n- Mentor & Lead, ACM (2012)\n",
            "\n- **Mentor & Lead**, ACM (2012)\n",
        ] {
            assert!(md.contains(part), "{template}: {part:?} missing in {md}");
        }
    }
}

#[test]
fn test_to_source_md_education_degrees_certifications_or_both() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let md = |loaded: &Loaded| to_source(&store, loaded, &md_options("long", false)).unwrap();
    let both = md(&loaded);
    assert!(both.contains(")\n\n### Certifications\n\n- "), "{both}");
    let degrees = loaded.cv.profile.education.clone();
    loaded.cv.profile.education.clear();
    let alone = md(&loaded);
    assert!(
        alone.contains("## Education\n\n### Certifications\n\n- "),
        "{alone}"
    );
    loaded.cv.profile.education = degrees;
    loaded.cv.profile.certifications.clear();
    let none = md(&loaded);
    assert!(
        !none.contains("Certifications") && !none.contains("\n\n\n"),
        "{none}"
    );
}

#[test]
fn test_to_source_md_short_teaching_period_and_trimmed_bold() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.profile.education[0].degree = "PhD ".into();
    let short = to_source(&store, &loaded, &md_options("short", false)).unwrap();
    assert!(short.contains("\n- **Example University:** "), "{short}");
    assert!(short.contains("\n- **PhD**, "), "{short}");
    let teaching = short.split("## Teaching").nth(1).unwrap_or_default();
    let teaching = teaching.split("\n## ").next().unwrap_or_default();
    assert!(!teaching.contains("###"), "{teaching}");
    let year = Options {
        period: Period::year(2025),
        ..md_options("long", false)
    };
    let md = to_source(&store, &loaded, &year).unwrap();
    assert!(md.contains("\n\n2025\n\n"), "{md}");
}

#[test]
fn test_render_md_ignores_a_style_it_has_no_use_for() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let styled = Options {
        style: StyleOverride {
            look: Some(Look::Fancy),
            palette: Some(Palette::Forest),
            ..StyleOverride::default()
        },
        ..md_options("long", false)
    };
    assert!(!styled.is_trial() && styled.fires_hooks());
    let written = render(&store, &loaded, &styled).unwrap();
    assert_eq!(written, store.path("out/ada-example-long.md"));
}

/// Every field a Markdown CV prints from the data, set to `hostile`.
fn hostile_cv(loaded: &mut Loaded, hostile: &str) {
    let cv = &mut loaded.cv;
    let profile = &mut cv.profile;
    profile.headline = Some(hostile.into());
    profile.summary = Some(hostile.into());
    profile.teaching_summary = Some(hostile.into());
    profile.teaching_topics = Some(hostile.into());
    profile.education[0].field = hostile.into();
    cv.employment[0].title = hostile.into();
    cv.employment[0].bullets = vec![hostile.into()];
    cv.service[0].group = hostile.into();
    cv.service[0].roles[0].notes = vec![hostile.into()];
    loaded.settings.cv.talks_note = Some(hostile.into());
    let talk = &mut cv.talks[0];
    talk.kind = hostile.into();
    talk.speakers = vec![hostile.into()];
    talk.title = hostile.into();
    talk.event = hostile.into();
    talk.location = Some(hostile.into());
    talk.event_dates = Some(hostile.into());
    cv.advising.note = Some(hostile.into());
    cv.advising.other = vec![hostile.into()];
    cv.grants.note = Some(hostile.into());
    cv.publications[0].title = hostile.into();
    cv.custom = every_layout();
    for section in &mut cv.custom {
        section.title = hostile.into();
        section.entries[0].label = Some(hostile.into());
        section.entries[0].title = Some(hostile.into());
    }
}

/// Fails when `markdown` holds HTML, code, math, a footnote, a code block,
/// a table, a link a CV may not have, or a heading with attributes.
fn assert_no_markup(markdown: &str, what: &str) {
    use pulldown_cmark::{Event, Parser, Tag};
    for event in Parser::new_ext(markdown, crate::testing::every_markdown_extension()) {
        let fine = match &event {
            Event::Start(Tag::Link { dest_url, .. }) => crate::link::is_linkable(dest_url),
            Event::Start(Tag::Heading {
                id, classes, attrs, ..
            }) => id.is_none() && classes.is_empty() && attrs.is_empty(),
            Event::Start(Tag::CodeBlock(_) | Tag::Table(_) | Tag::HtmlBlock)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::Code(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_) => false,
            _ => true,
        };
        assert!(fine, "{what}: {event:?}");
    }
}

#[test]
fn test_to_source_tex_and_html_escape_hostile_talks_and_their_note() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let hostile = r#"\input{/etc/hostname} <script>alert(1)</script> % # $ & @preamble{"x"}"#;
    hostile_cv(&mut loaded, hostile);
    let tex = to_source(&store, &loaded, &options("long", false)).unwrap();
    assert!(!tex.contains(r"\input{"), "{tex}");
    assert!(
        tex.contains(r"\textbackslash{}input\{/etc/hostname\}"),
        "{tex}"
    );
    let html = to_source(&store, &loaded, &html_options("long")).unwrap();
    assert!(!html.contains("<script>"), "{html}");
    let escaped = "&lt;script&gt;alert(1)&lt;/script&gt;";
    let talks = html.split("Invited Lectures").nth(1).unwrap_or_default();
    assert!(
        talks.matches(escaped).count() >= 2,
        "a talk and the note: {html}"
    );
}

#[test]
fn test_to_source_md_no_value_makes_markup_anywhere_in_the_document() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let hostile = "{#x onclick=a} <b>*x*</b> [l](javascript:a) (1) a) @c www.x.y \
                   https://x.y $m$ `c` | t | ~~s~~ ^s^ [^f] \\";
    hostile_cv(&mut loaded, hostile);
    for template in ["long", "short", "resume"] {
        let md = to_source(&store, &loaded, &md_options(template, false)).unwrap();
        assert_no_markup(&md, template);
        assert!(md.contains(r"\{\#x onclick=a\}"), "{template}: {md}");
    }
}

#[test]
fn test_blank_section_names_make_no_trial() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let blank = Options {
        sections: vec![String::new(), " ".into()],
        ..options("long", false)
    };
    assert!(
        !blank.is_trial() && blank.fires_hooks(),
        "the usual file fires the usual hooks"
    );
    let written = render(&store, &loaded, &blank).unwrap();
    assert_eq!(written, store.path("out/ada-example-long.tex"));
}

#[test]
fn test_to_source_md_a_period_with_nothing_in_it_ends_with_one_newline() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let empty = Options {
        period: Period::year(1900),
        ..md_options("long", false)
    };
    let md = to_source(&store, &loaded, &empty).unwrap();
    assert!(!md.contains("\n## ") && md.contains("\n\n1900\n"), "{md}");
    assert!(md.ends_with('\n') && !md.ends_with("\n\n"), "{md:?}");
}

/// The kinds of element `markdown` opens, in order.
fn structure(markdown: &str) -> Vec<String> {
    use pulldown_cmark::{Event, Parser};
    let events = Parser::new_ext(markdown, crate::testing::every_markdown_extension());
    let kind = |tag: String| {
        tag.split(['(', ' ', '{'])
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    events
        .filter_map(|event| match event {
            Event::Start(tag) => Some(kind(format!("{tag:?}"))),
            _ => None,
        })
        .collect()
}

/// Values that would start a block if a line began with them.
const LINE_STARTS: [&str; 19] = [
    "# h",
    "1. x",
    "2) y",
    "- x",
    "+ x",
    "* x",
    "> q",
    "===",
    "---",
    "    code",
    "| a | b |",
    "[x]: https://e.x",
    "<div>",
    "*x*",
    "a\n\nb",
    "(1) x",
    "a) x",
    ": d",
    "```",
];

#[test]
fn test_to_source_md_no_value_changes_the_document_s_structure() {
    let shape = |value: &str| {
        let (_dir, store, mut loaded) = crate::testing::loaded();
        hostile_cv(&mut loaded, value);
        let md = |template| to_source(&store, &loaded, &md_options(template, false)).unwrap();
        ["long", "short", "resume"].map(|template| structure(&md(template)))
    };
    let plain = shape("plain");
    for value in LINE_STARTS {
        assert_eq!(shape(value), plain, "{value:?}");
    }
}

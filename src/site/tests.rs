//! Tests for building a site from a data folder.

use super::*;
use crate::testing::put;

/// Options for a build without PDFs (no LaTeX in unit tests).
const OPTIONS: Options = Options {
    pdfs: false,
    year: 2026,
};

/// The built file `rel` in `out`.
fn read(out: &Path, rel: &str) -> String {
    std::fs::read_to_string(out.join(rel)).unwrap()
}

/// Builds the test data folder's site into a new folder; returns the
/// folder and what the build made. `pages` are written to `site/pages/`
/// first, each a path and its text.
fn built_with(pages: &[(&str, &str)]) -> (tempfile::TempDir, Built) {
    let (_dir, store, loaded) = crate::testing::loaded();
    for (rel, text) in pages {
        put(&store, &format!("site/pages/{rel}"), text);
    }
    let out = tempfile::tempdir().unwrap();
    let built = build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    (out, built)
}

/// Whether `text` holds every one of `parts`.
fn has_all(text: &str, parts: &[&str]) -> bool {
    parts.iter().all(|part| text.contains(part))
}

#[test]
fn test_build_makes_the_built_in_pages_the_data_fills() {
    let (out, built) = built_with(&[]);
    let want = ["/", "/research/", "/teaching/", "/service/", "/404.html"];
    assert_eq!(built.pages, want, "no CV page unless `show` names it");
    let home = read(out.path(), "index.html");
    let menu = r#"<li><a href="/research/">Research</a></li>"#;
    assert!(home.starts_with("<!doctype html>"), "{home}");
    assert!(
        has_all(&home, &["<h1>Ada Example", menu, "Built with <a"]),
        "{home}"
    );
    let research = read(out.path(), "research/index.html");
    let current = r#"<a href="/research/" aria-current="page">Research</a>"#;
    assert!(
        has_all(&research, &[current, r#"<ol class="pubs" reversed>"#]),
        "{research}"
    );
    assert!(read(out.path(), "css/site.css").contains("--accent: #"));
    let teaching = read(out.path(), "teaching/index.html");
    assert!(
        teaching.contains("Example University · Taught Fall 2023, Spring 2024")
            && !teaching.contains("40 students"),
        "the terms, without their notes: {teaching}"
    );
    assert!(built.written.changed > 0 && out.path().join(write::MANIFEST).exists());
}

#[test]
fn test_build_teaching_page_lists_courses_missing_listings_or_terms() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.teaching = serde_norway::from_str(
        "- title: Data Structures\n  school: Example University\n\
         - title: Algorithms\n  cv_code: CS 300\n  school: Example University\n  offerings:\n  - term: Fall 2025\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let teaching = read(out.path(), "teaching/index.html");
    let bare = "<li><h3>Data Structures</h3>\n    <p class=\"meta\">Example University</p></li>";
    assert!(
        teaching.contains(bare),
        "a course with only a title and a school, as `vitae add course` makes one: {teaching}"
    );
    let taught = "<li><h3>CS 300: Algorithms</h3>\n    \
                  <p class=\"meta\">Example University · Taught Fall 2025</p></li>";
    assert!(teaching.contains(taught), "terms, no listing: {teaching}");
}

#[test]
fn test_build_research_page_lists_talks_and_their_note() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.settings.cv.talks_note = Some("I also give seminars.".into());
    loaded.cv.talks[1].review = true;
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let research = read(out.path(), "research/index.html");
    let parts = [
        r#"<ul class="talks">"#,
        "Spacing in Practice",
        "I also give seminars.",
    ];
    assert!(has_all(&research, &parts), "{research}");
    assert!(
        !research.contains("Bridge Programs"),
        "a talk to review: {research}"
    );
}

#[test]
fn test_build_research_page_escapes_hostile_talks_and_note() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let hostile = "<script>alert(1)</script>";
    loaded.settings.cv.talks_note = Some(hostile.into());
    loaded.cv.talks[0].title = hostile.into();
    loaded.cv.talks[0].event = hostile.into();
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let research = read(out.path(), "research/index.html");
    assert!(!research.contains("<script>"), "{research}");
    let escaped = "&lt;script&gt;alert(1)&lt;/script&gt;";
    assert_eq!(research.matches(escaped).count(), 3, "{research}");
}

#[test]
fn test_build_makes_the_cv_page_only_when_shown_and_no_pdfs_without_it() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let with_pdfs = Options {
        pdfs: true,
        year: 2026,
    };
    let out = tempfile::tempdir().unwrap();
    let built = build(&store, &loaded, &with_pdfs, out.path()).unwrap();
    assert!(!built.pages.contains(&"/cv/".to_owned()));
    assert!(
        !out.path().join("cv").exists(),
        "no CV page, so no PDFs (and no LaTeX)"
    );
    loaded.settings.site.show = vec!["cv".into()];
    let built = build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    assert!(built.pages.contains(&"/cv/".to_owned()));
    assert!(read(out.path(), "cv/index.html").contains(r#"<section class="cv-employment">"#));
    assert!(read(out.path(), "index.html").contains(r#"<li><a href="/cv/">CV</a></li>"#));
}

#[test]
fn test_build_nav_hide_keeps_the_page_but_not_its_menu_item() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.settings.site.nav_hide = vec!["research".into()];
    let out = tempfile::tempdir().unwrap();
    let built = build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    assert!(
        built.pages.contains(&"/research/".to_owned()),
        "still built"
    );
    let home = read(out.path(), "index.html");
    assert!(
        !home.contains(">Research</a>") && home.contains(">Teaching</a>"),
        "{home}"
    );
    let listed = list_pages(&store, &loaded).unwrap();
    let research = listed.iter().find(|page| page.url == "/research/").unwrap();
    assert_eq!(research.menu, None);
}

/// A site built from three highlighted projects (one with a link, role and
/// status, a finished one with only a status, a bare one), with `site`
/// changed by `settings` first.
fn projects_site(settings: impl FnOnce(&mut settings::SiteSettings)) -> tempfile::TempDir {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.projects = serde_norway::from_str(
        "- title: Live\n  url: https://example.org/live/\n  links:\n  - label: Docs\n    url: https://example.org/docs/\n  role: lead\n  status: alpha\n  start: 2021\n  highlight: true\n\
         - title: Done\n  description: Did it.\n  status: archive\n  start: 2015\n  end: 2018\n  highlight: true\n\
         - title: Bare\n  highlight: true\n",
    )
    .unwrap();
    settings(&mut loaded.settings.site);
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    out
}

#[test]
fn test_build_projects_page_lists_role_status_and_years() {
    let out = projects_site(|_| {});
    let page = read(out.path(), "projects/index.html");
    let list = page.split(r#"<ul class="project-list">"#).nth(1).unwrap();
    let list = list.split("</ul>").next().unwrap();
    for part in [
        r#"<p class="card-links"><a href="https://example.org/docs/">Docs</a></p><p class="meta">Lead · alpha · 2021 – Current</p></li>"#,
        "<p>Did it.</p>",
        r#"<p class="meta">archive · 2015 – 2018</p></li>"#,
        "<li><h3>Bare</h3>\n    </li>",
    ] {
        assert!(list.contains(part), "{part} missing: {list}");
    }
    let blank = list.trim().lines().any(|line| line.trim().is_empty());
    assert!(!blank, "one block, for a Markdown page: {list}");
    assert!(!page.contains(r#"class="cards""#), "{page}");
}

#[test]
fn test_build_home_links_the_projects_page_when_it_is_built() {
    let out = projects_site(|site| site.nav_hide = vec!["projects".into()]);
    let home = read(out.path(), "index.html");
    let card_meta = r#"<p class="meta">Lead · alpha</p></article>"#;
    let link = r#"<p class="more"><a href="/projects/">All projects &rarr;</a></p>"#;
    assert!(home.contains(card_meta) && home.contains(link), "{home}");
    assert!(
        !home.contains(">Projects</a>") && home.contains(">Research</a>"),
        "not in the menu: {home}"
    );
    let out = projects_site(|site| site.hide = vec!["projects".into()]);
    let home = read(out.path(), "index.html");
    assert!(
        !home.contains("All projects") && home.contains(card_meta),
        "no page, no link; the cards stay: {home}"
    );
}

#[test]
fn test_build_home_cards_print_only_the_meta_a_project_has() {
    let out = projects_site(|_| {});
    let home = read(out.path(), "index.html");
    let cards = home.split(r#"<div class="cards">"#).nth(1).unwrap();
    let cards = cards.split("</div>").next().unwrap();
    let parts = [
        r#"<p class="meta">archive</p></article>"#,
        "<h3>Bare</h3>\n  </article>",
    ];
    assert!(has_all(cards, &parts), "status alone, no years: {cards}");
    let blank = cards.trim().lines().any(|line| line.trim().is_empty());
    assert!(!blank, "{cards}");
}

#[test]
fn test_build_own_page_can_list_projects_in_one_block() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.projects =
        serde_norway::from_str("- title: Bare\n- title: Done\n  status: archive\n").unwrap();
    let lab = "# Lab\n\n{% from \"partials/lists.html.j2\" import project_list %}\n\
               {{ project_list(data.projects) }}\n\nAfter.\n";
    put(&store, "site/pages/lab.md", lab);
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let page = read(out.path(), "lab/index.html");
    let parts = [
        r#"<ul class="project-list">"#,
        "<li><h3>Bare</h3>\n    </li>",
        r#"<p class="meta">archive</p></li>"#,
        "<p>After.</p>",
    ];
    assert!(has_all(&page, &parts), "{page}");
    assert!(!page.contains("<pre>"), "one HTML block: {page}");
}

#[test]
fn test_build_projects_page_escapes_role_and_status_once_and_drops_blanks() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.projects = serde_norway::from_str(
        "- title: X\n  role: '<b>'\n  status: 'R&D'\n- title: Y\n  role: ' '\n  status: archive\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let page = read(out.path(), "projects/index.html");
    let parts = [
        r#"<p class="meta">&lt;b&gt; · R&amp;D</p>"#,
        r#"<p class="meta">archive</p>"#,
    ];
    assert!(has_all(&page, &parts), "{page}");
}

#[test]
fn test_build_shows_service_notes_only_when_published() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.service[0].roles[0].notes = vec!["Chaired the <review>".into()];
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    assert!(!read(out.path(), "service/index.html").contains("Chaired"));
    loaded.settings.site.service_notes = true;
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let service = read(out.path(), "service/index.html");
    assert!(
        service.contains("<ul class=\"notes\">\n      <li>Chaired the &lt;review&gt;</li>"),
        "{service}"
    );
}

#[test]
fn test_build_footer_draws_icons_and_links_the_credit() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let link = |name: &str, icon: Option<&str>| settings::Social {
        name: name.into(),
        url: "https://example.org/ada".into(),
        icon: icon.map(str::to_owned),
    };
    loaded.settings.site.social = vec![
        link("GitHub", Some("github")),
        link("ORCID", Some("/images/orcid.svg")),
        link("Blog", None),
    ];
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let home = read(out.path(), "index.html");
    let parts = [
        r#"aria-label="GitHub"><svg class="icon""#,
        r#"aria-label="ORCID"><img class="icon" src="/images/orcid.svg" alt=""></a>"#,
        r#"aria-label="Blog">Blog</a>"#,
        r#"Built with <a href="https://github.com/lionelle/vitae">vitae</a>"#,
    ];
    for part in parts {
        assert!(home.contains(part), "{part} missing from {home}");
    }
}

#[test]
fn test_build_index_page_is_the_home_page_introduction() {
    let (out, _) = built_with(&[("index.md", "Hello, **reader**.\n")]);
    let home = read(out.path(), "index.html");
    let intro = "<p>Hello, <strong>reader</strong>.</p>";
    assert!(
        has_all(&home, &[intro, r#"class="intro""#, "<h1>Ada Example"]),
        "{home}"
    );
}

#[test]
fn test_build_own_page_can_list_data_and_join_the_menu() {
    let talks = "---\ntitle: Talks\nnav: 9\n---\n# Talks\n\n\
                 {% from \"partials/lists.html.j2\" import talk_list %}\n\
                 {{ talk_list(data.presentations.talks) }}\n\nAfter.\n";
    let (out, built) = built_with(&[("talks.md", talks)]);
    assert!(built.pages.contains(&"/talks/".to_owned()));
    let page = read(out.path(), "talks/index.html");
    let current = r#"<a href="/talks/" aria-current="page">Talks</a>"#;
    assert!(
        has_all(&page, &[r#"<ul class="talks">"#, "<p>After.</p>", current]),
        "{page}"
    );
    assert!(
        !page.contains("<pre>"),
        "a partial stays one HTML block: {page}"
    );
}

#[test]
fn test_build_own_page_takes_a_built_in_page_s_place() {
    let research = "---\ntitle: My Research\n---\n<h1>Mine</h1>\n";
    let (out, _) = built_with(&[("research.html", research)]);
    let page = read(out.path(), "research/index.html");
    let parts = [
        "<h1>Mine</h1>",
        "<title>My Research | Ada Example</title>",
        r#"aria-current="page">My Research</a>"#,
    ];
    assert!(has_all(&page, &parts), "{page}");
    assert!(
        !page.contains(r#"<ol class="pubs""#),
        "the built-in list is gone"
    );
}

#[test]
fn test_build_markdown_page_never_makes_a_link_of_cv_text() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.profile.headline = Some("[x](javascript:alert(1)) {onclick=y}".into());
    put(
        &store,
        "site/pages/about.md",
        "# About {{ data.profile.headline }}\n\n{{ data.profile.headline }}\n",
    );
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let page = read(out.path(), "about/index.html");
    assert!(
        !page.contains("href=\"javascript") && !page.contains(" onclick="),
        "{page}"
    );
    assert!(
        page.contains("<p>[x](javascript:alert(1)) {onclick=y}</p>"),
        "the text stays as written, harmless: {page}"
    );
}

#[test]
fn test_build_markdown_page_never_takes_an_image_or_a_link_definition_from_cv_text() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let headline = "![x](https://tracker.example/p.png)\n\n[lab]: https://evil.example\n";
    loaded.cv.profile.headline = Some(headline.into());
    let page = "{{ data.profile.headline }}\n\nSee [lab].\n\n[lab]: https://lab.example\n";
    put(&store, "site/pages/about.md", page);
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let page = read(out.path(), "about/index.html");
    assert!(
        !page.contains("<img") && !page.contains("evil.example\""),
        "{page}"
    );
    assert!(
        page.contains(r#"<a href="https://lab.example">lab</a>"#),
        "{page}"
    );
}

#[test]
fn test_insert_refuses_a_path_taken_in_another_case() {
    let mut files = Files::new();
    insert(&mut files, "research/index.html".into(), Vec::new()).unwrap();
    let err = insert(&mut files, "Research/index.html".into(), Vec::new()).unwrap_err();
    assert!(
        err.to_string().contains("two things would be written"),
        "{err}"
    );
}

#[test]
fn test_build_settings_hide_pages_set_the_menu_and_drop_the_credit() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let site = &mut loaded.settings.site;
    site.hide = vec!["service".into()];
    site.credit = false;
    site.nav = vec![crate::model::Link {
        label: "Start".into(),
        url: "/".into(),
    }];
    let out = tempfile::tempdir().unwrap();
    let built = build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    assert!(!built.pages.contains(&"/service/".to_owned()));
    let home = read(out.path(), "index.html");
    assert!(
        home.contains(r#"<a href="/" aria-current="page">Start</a>"#)
            && !home.contains(">Research</a>")
    );
    assert!(!home.contains("Built with"));
}

#[test]
fn test_build_copies_static_files_and_links_custom_css() {
    let (_dir, store, loaded) = crate::testing::loaded();
    put(&store, "site/static/CNAME", "example.org\n");
    put(&store, "site/static/css/custom.css", "h1 { color: red; }\n");
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    assert_eq!(read(out.path(), "CNAME"), "example.org\n");
    assert!(
        read(out.path(), "index.html")
            .contains(r#"<link rel="stylesheet" href="/css/custom.css">"#)
    );
    put(&store, "site/static/css/site.css", "mine");
    let err = build(&store, &loaded, &OPTIONS, out.path())
        .unwrap_err()
        .to_string();
    assert!(err.contains("css/site.css"), "{err}");
}

#[test]
fn test_build_refuses_to_publish_a_private_value() {
    let (_dir, store, loaded) = crate::testing::loaded();
    put(&store, "private.yml", "phone: 555-0100\n");
    put(&store, "site/pages/contact.md", "Call 555-0100.\n");
    let out = tempfile::tempdir().unwrap();
    let err = build(&store, &loaded, &OPTIONS, out.path())
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("contact/index.html") && err.contains("private.yml"),
        "{err}"
    );
    assert!(
        !out.path().join("index.html").exists(),
        "nothing is written"
    );
}

#[test]
fn test_build_escapes_hostile_data_and_names_a_bad_page() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let hostile = "<script>alert(1)</script>";
    loaded.cv.projects =
        serde_norway::from_str(&format!("- title: '{hostile}'\n  highlight: true\n")).unwrap();
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let home = read(out.path(), "index.html");
    assert!(
        !home.contains("<script>") && home.contains("&lt;script&gt;"),
        "{home}"
    );
    put(&store, "site/pages/broken.md", "{{ data.nope.deeper }}\n");
    let err = build(&store, &loaded, &OPTIONS, out.path())
        .unwrap_err()
        .to_string();
    assert!(err.contains("site/pages/broken.md"), "{err}");
}

#[test]
fn test_build_writes_a_sitemap_only_with_an_address() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    assert!(!out.path().join("sitemap.xml").exists());
    loaded.settings.site.url = Some("https://ada.example.org/".into());
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let sitemap = read(out.path(), "sitemap.xml");
    let research = "<url><loc>https://ada.example.org/research/</loc></url>";
    assert!(
        sitemap.starts_with("<?xml") && sitemap.contains(research),
        "{sitemap}"
    );
    assert!(!sitemap.contains("404"), "{sitemap}");
    let home = read(out.path(), "index.html");
    assert!(
        home.contains(r#"<link rel="canonical" href="https://ada.example.org/">"#),
        "{home}"
    );
}

#[test]
fn test_build_describes_the_person_on_the_home_page_only() {
    let (_dir, store, mut loaded) = crate::testing::loaded();
    loaded.cv.profile.interests = vec!["</script><script>alert(1)</script>".into()];
    let out = tempfile::tempdir().unwrap();
    build(&store, &loaded, &OPTIONS, out.path()).unwrap();
    let home = read(out.path(), "index.html");
    let script = home
        .split(r#"<script type="application/ld+json">"#)
        .nth(1)
        .unwrap();
    let json = script.split("</script>").next().unwrap();
    let person: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(
        (person["@type"].as_str(), person["name"].as_str()),
        (Some("Person"), Some("Ada Example"))
    );
    assert_eq!(
        person["knowsAbout"][0],
        "</script><script>alert(1)</script>"
    );
    assert!(!json.contains('<'), "{json}");
    assert!(!read(out.path(), "research/index.html").contains("application/ld+json"));
}

#[test]
fn test_build_goes_to_site_out_by_default_and_names_a_broken_layout() {
    let (_dir, store, loaded) = crate::testing::loaded();
    let out = loaded.settings.site.out_dir(&store);
    let built = build(&store, &loaded, &OPTIONS, &out).unwrap();
    assert_eq!(built.out, store.path(settings::OUT));
    assert!(store.path("out/site/index.html").exists());
    put(&store, "site/templates/layout.html.j2", "{% if %}");
    let err = build(&store, &loaded, &OPTIONS, &out)
        .unwrap_err()
        .to_string();
    assert!(err.contains("layout.html.j2"), "{err}");
}

#[test]
fn test_site_view_gives_the_photo_its_full_address() {
    let (_dir, _store, mut loaded) = crate::testing::loaded();
    loaded.settings.site.url = Some("https://ada.example.org/".into());
    loaded.settings.site.photo = Some("/images/me.jpg".into());
    loaded.cv.profile.suffix = None;
    let data = export::export(&loaded.cv, &loaded.settings);
    let view = site_view(&loaded, &data, 2026, false);
    assert_eq!(
        view.photo_url.as_deref(),
        Some("https://ada.example.org/images/me.jpg")
    );
    assert_eq!(view.full_name, "Ada Example");
    loaded.settings.site.photo = Some("https://cdn.example.org/me.jpg".into());
    let view = site_view(&loaded, &data, 2026, false);
    assert_eq!(
        view.photo_url.as_deref(),
        Some("https://cdn.example.org/me.jpg")
    );
}

#[test]
fn test_pdf_label_names_each_cv() {
    let labels = ["long", "short", "resume", "teaching-cv"].map(pdf_label);
    assert_eq!(
        labels,
        ["Curriculum Vitae", "Short CV", "Résumé", "teaching-cv"]
    );
}

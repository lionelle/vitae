//! Tests for reading a site's pages and placing them.

use super::*;

#[test]
fn test_split_front_matter_or_none() {
    let (meta, body) = split("---\ntitle: About\nnav: 2\n---\nHello\n").unwrap();
    assert_eq!(
        (meta.title.as_deref(), meta.nav, body),
        (Some("About"), Some(2), "Hello\n")
    );
    let (meta, body) = split("---\r\ntitle: A\r\n---\r\nHi").unwrap();
    assert_eq!((meta.title.as_deref(), body), (Some("A"), "Hi"));
    assert_eq!(
        split("No front matter").unwrap(),
        (FrontMatter::default(), "No front matter")
    );
    assert_eq!(
        split("---\n\n---\nBody").unwrap(),
        (FrontMatter::default(), "Body")
    );
    assert!(
        split("---\ntitle: open\nBody")
            .unwrap_err()
            .contains("closing")
    );
    assert!(
        split("---\ncolour: red\n---\n")
            .unwrap_err()
            .contains("front matter")
    );
}

#[test]
fn test_url_of_page_files() {
    let cases = [
        ("index.md", "/"),
        ("research.md", "/research/"),
        ("talks/index.html", "/talks/"),
        ("talks/2026.md", "/talks/2026/"),
        ("align-online.htm", "/align-online/"),
        ("talks/myindex.md", "/talks/myindex/"),
        ("404.md", "/404.html"),
    ];
    for (source, url) in cases {
        assert_eq!(url_of(source).unwrap(), url, "{source}");
    }
    assert!(url_of("my notes.md").unwrap_err().contains("no plain name"));
}

#[test]
fn test_permalink_keeps_pages_inside_the_site() {
    let cases = [
        ("/about", "/about/"),
        ("/about/", "/about/"),
        ("/404.html", "/404.html"),
        ("/a//b/", "/a/b/"),
        ("/", "/"),
    ];
    for (link, url) in cases {
        assert_eq!(permalink(link).unwrap(), url, "{link}");
    }
    for bad in [
        "about",
        "/../x",
        "/a/./b",
        "/a/../../etc",
        "/a b/",
        "/a\\b/",
        "/.github/workflows/x.yml",
        "/a/.hidden/",
        "/é/",
    ] {
        assert!(permalink(bad).is_err(), "{bad}");
    }
}

#[test]
fn test_file_for_urls() {
    assert_eq!(file_for("/"), "index.html");
    assert_eq!(file_for("/research/"), "research/index.html");
    assert_eq!(file_for("/404.html"), "404.html");
    assert_eq!(file_for("/a/b/"), "a/b/index.html");
}

#[test]
fn test_read_finds_pages_in_order_and_skips_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path();
    std::fs::create_dir(pages.join("talks")).unwrap();
    std::fs::write(pages.join("index.md"), "---\ntitle: Home\n---\n# Hi\n").unwrap();
    std::fs::write(pages.join("talks/2026.html"), "<p>x</p>").unwrap();
    std::fs::write(pages.join("moved.md"), "---\npermalink: /old/\n---\n").unwrap();
    std::fs::write(pages.join("notes.txt"), "not a page").unwrap();
    std::fs::write(pages.join(".draft.md"), "hidden").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", pages.join("link.md")).unwrap();
    let found = read(pages).unwrap();
    let summary: Vec<(&str, Kind, &str)> = found
        .iter()
        .map(|p| (p.source.as_str(), p.kind, p.url.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            ("index.md", Kind::Markdown, "/"),
            ("moved.md", Kind::Markdown, "/old/"),
            ("talks/2026.html", Kind::Html, "/talks/2026/"),
        ]
    );
    assert_eq!(found[0].body, "# Hi\n");
    assert_eq!(read(&pages.join("missing")).unwrap(), Vec::new());
}

#[test]
fn test_read_refuses_two_pages_at_one_address_and_skips_hidden_folders() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("research")).unwrap();
    std::fs::create_dir_all(dir.path().join(".drafts")).unwrap();
    std::fs::write(dir.path().join(".drafts/secret.md"), "not yet").unwrap();
    std::fs::write(dir.path().join("research.md"), "a").unwrap();
    assert_eq!(
        read(dir.path()).unwrap().len(),
        1,
        "the drafts folder is hidden"
    );
    std::fs::write(dir.path().join("research/index.md"), "b").unwrap();
    let err = read(dir.path()).unwrap_err().to_string();
    assert!(
        err.contains("research.md") && err.contains("research/index.md"),
        "{err}"
    );
}

#[test]
fn test_read_names_the_page_with_bad_front_matter_or_address() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "---\npermalink: ../up\n---\n").unwrap();
    let err = read(dir.path()).unwrap_err().to_string();
    assert!(
        err.contains("a.md") && err.contains("must start with"),
        "{err}"
    );
    std::fs::write(dir.path().join("a.md"), "---\nlayout: [1\n---\n").unwrap();
    let err = read(dir.path()).unwrap_err().to_string();
    assert!(
        err.contains("a.md") && err.contains("front matter"),
        "{err}"
    );
}

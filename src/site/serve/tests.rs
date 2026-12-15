//! Tests for the preview server: what a request gets, and when it builds.

use std::io::{Read, Write};
use std::net::TcpStream;

use super::*;
use crate::testing::put;

/// A built preview folder with a page, a stylesheet, a not-found page, a
/// hidden file and the manifest.
fn root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("lab")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(
        root.join("index.html"),
        "<html><body><p>Home</p></body></html>",
    )
    .unwrap();
    std::fs::write(root.join("lab/index.html"), "<body>Lab</body>").unwrap();
    std::fs::write(root.join("style.css"), "p {}").unwrap();
    std::fs::write(root.join("404.html"), "<body>Gone</body>").unwrap();
    std::fs::write(root.join(".git/config"), "secret").unwrap();
    std::fs::write(root.join(crate::site::write::MANIFEST), "index.html\n").unwrap();
    dir
}

/// The body of `reply` as text.
fn body(reply: &Reply) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

#[test]
fn test_preview_and_publish_folders_sit_in_the_output_folder_snapshot_skips() {
    let out = Path::new(OUT_DIR);
    assert!(Path::new(PREVIEW).starts_with(out));
    assert!(Path::new(crate::site::settings::OUT).starts_with(out));
}

#[test]
fn test_reply_serves_files_and_pages_with_the_reload_script() {
    let dir = root();
    let state = State {
        build: 4,
        error: None,
    };
    let home = reply(dir.path(), "/", &state);
    assert_eq!(
        (home.status, home.content_type, home.location.as_deref()),
        (200, "text/html; charset=utf-8", None)
    );
    let page = body(&home);
    assert!(
        page.starts_with(r#"<html><body><p>Home</p><script data-build="4">"#)
            && page.contains(BUILD_PATH)
            && page.ends_with("</script>\n</body></html>"),
        "{page}"
    );
    assert!(body(&reply(dir.path(), "/lab/?x=1#top", &state)).contains("Lab"));
    assert!(body(&reply(dir.path(), "/lab/index.html", &state)).contains("Lab"));
    let css = reply(dir.path(), "/style.css", &state);
    assert_eq!(
        (css.content_type, css.body),
        ("text/css; charset=utf-8", b"p {}".to_vec())
    );
}

#[test]
fn test_reply_appends_the_script_to_a_page_without_a_body_tag() {
    let dir = root();
    std::fs::write(dir.path().join("bare.html"), "<p>Bare</p>").unwrap();
    let page = body(&reply(dir.path(), "/bare.html", &State::default()));
    assert!(
        page.starts_with(r#"<p>Bare</p><script data-build="0">"#) && page.ends_with("</script>"),
        "{page}"
    );
}

#[test]
fn test_reply_redirects_a_folder_named_without_its_slash() {
    let dir = root();
    let moved = reply(dir.path(), "/lab?x=1", &State::default());
    assert_eq!(
        (moved.status, moved.location.as_deref()),
        (301, Some("/lab/"))
    );
    let doubled = reply(dir.path(), "//lab", &State::default());
    assert_eq!(
        doubled.location.as_deref(),
        Some("/lab/"),
        "never to a host"
    );
}

#[test]
fn test_reply_answers_404_for_what_is_not_there_or_not_allowed() {
    let dir = root();
    let state = State::default();
    for url in [
        "/missing/",
        "/../etc/passwd",
        "/%2e%2e/%2e%2e/etc/passwd",
        "/.git/config",
        "/.vitae-site",
        "/./index.html",
        "/a\\b",
        "/%5c",
        "/%zz",
        "/%00",
    ] {
        let answer = reply(dir.path(), url, &state);
        assert_eq!(answer.status, 404, "{url}");
        assert!(body(&answer).contains("Gone"), "{url}");
    }
}

#[test]
fn test_reply_without_a_not_found_page_gives_one_that_reloads() {
    let bare = tempfile::tempdir().unwrap();
    let answer = reply(bare.path(), "/", &State::default());
    let page = body(&answer);
    assert_eq!(
        (answer.status, answer.content_type),
        (404, "text/html; charset=utf-8")
    );
    assert!(
        page.contains("Nothing here (yet).") && page.contains(BUILD_PATH),
        "{page}"
    );
}

#[test]
fn test_reply_serves_well_known_files() {
    let dir = root();
    std::fs::create_dir_all(dir.path().join(".well-known")).unwrap();
    std::fs::write(dir.path().join(".well-known/security.txt"), "hi").unwrap();
    let answer = reply(dir.path(), "/.well-known/security.txt", &State::default());
    assert_eq!((answer.status, answer.body), (200, b"hi".to_vec()));
}

#[cfg(unix)]
#[test]
fn test_resolve_refuses_a_link_out_of_the_preview() {
    let dir = root();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();
    let secret = outside.path().join("secret.txt");
    std::os::unix::fs::symlink(secret, dir.path().join("file.txt")).unwrap();
    assert_eq!(resolve(dir.path(), "/out/secret.txt"), None);
    assert_eq!(resolve(dir.path(), "/file.txt"), None);
    assert_eq!(
        resolve(dir.path(), "/lab"),
        Some(dir.path().join("lab/index.html"))
    );
}

#[test]
fn test_reply_gives_the_build_state() {
    let dir = root();
    let state = State {
        build: 3,
        error: Some("site/pages/x.md: <bad>".into()),
    };
    let answer = reply(dir.path(), BUILD_PATH, &state);
    let json: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(
        (json["build"].as_u64(), json["error"].as_str()),
        (Some(3), Some("site/pages/x.md: <bad>"))
    );
}

#[test]
fn test_decode_valid_and_malformed_escapes() {
    assert_eq!(decode("/a%20b/%C3%A9").as_deref(), Some("/a b/é"));
    assert_eq!(decode("/plain").as_deref(), Some("/plain"));
    for bad in ["/%", "/%2", "/%G0", "/%FF", "/a%00b"] {
        assert_eq!(decode(bad), None, "{bad}");
    }
}

#[test]
fn test_content_type_by_extension() {
    let types = ["x.PDF", "x.svg", "x.woff2", "x", "x.html", "refs.bib"]
        .map(|file| content_type(Path::new(file)));
    assert_eq!(
        types,
        [
            "application/pdf",
            "image/svg+xml",
            "font/woff2",
            "application/octet-stream",
            "text/html; charset=utf-8",
            "text/plain; charset=utf-8",
        ]
    );
}

#[test]
fn test_allowed_host_takes_loopback_names_only() {
    for host in ["127.0.0.1:8080", "localhost:8080", "LOCALHOST:8080"] {
        assert!(allowed_host(Some(host), 8080), "{host}");
    }
    assert!(allowed_host(Some("localhost"), 80));
    for host in [
        None,
        Some(""),
        Some("localhost"),
        Some("evil.example:8080"),
        Some("127.0.0.1:9999"),
        Some("127.0.0.1.evil.example:8080"),
    ] {
        assert!(!allowed_host(host, 8080), "{host:?}");
    }
}

#[test]
fn test_snapshot_sees_data_files_but_not_output_or_hidden_ones() {
    let (_dir, store) = crate::testing::folder();
    put(&store, "site/pages/index.md", "Hi");
    put(&store, "site/static/.well-known/security.txt", "x");
    put(&store, "site/static/.DS_Store", "x");
    put(&store, "out/site-preview/index.html", "x");
    put(&store, ".git/HEAD", "x");
    let seen: Vec<String> = snapshot(&store).unwrap().into_keys().collect();
    assert_eq!(
        seen,
        [
            "profile.yml",
            "site/pages/index.md",
            "site/static/.well-known/security.txt"
        ]
    );
}

#[test]
fn test_snapshot_sees_a_changed_time() {
    let (_dir, store) = crate::testing::folder();
    let before = snapshot(&store).unwrap();
    let file = std::fs::File::options()
        .write(true)
        .open(store.path("profile.yml"))
        .unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    assert_ne!(snapshot(&store).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn test_snapshot_follows_a_linked_file_at_the_top() {
    let (_dir, store) = crate::testing::folder();
    let elsewhere = tempfile::tempdir().unwrap();
    let bib = elsewhere.path().join("library.bib");
    std::fs::write(&bib, "").unwrap();
    std::os::unix::fs::symlink(&bib, store.path("publications.bib")).unwrap();
    let before = snapshot(&store).unwrap();
    assert!(before.contains_key("publications.bib"));
    let file = std::fs::File::options().write(true).open(&bib).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    assert_ne!(snapshot(&store).unwrap(), before);
}

/// The response to `method path` from `preview`, sent from another thread
/// while the preview steps until it is answered.
fn request(preview: &mut Preview, method: &str, path: &str, host: &str) -> String {
    let address = preview.address();
    let text = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let client = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    });
    for _ in 0..60 {
        if client.is_finished() {
            break;
        }
        preview.step().unwrap();
    }
    client.join().unwrap()
}

/// The response to `GET path` from `preview`, as a browser here asks.
fn get(preview: &mut Preview, path: &str) -> String {
    let host = preview.address().to_string();
    request(preview, "GET", path, &host)
}

/// A preview of the test data folder (with `extra` pages) on any free
/// port, built once, and the folder.
fn started(extra: &[(&str, &str)]) -> (tempfile::TempDir, Store, Preview) {
    let (dir, store, _loaded) = crate::testing::loaded();
    for (rel, text) in extra {
        put(&store, rel, text);
    }
    let options = Options {
        pdfs: false,
        year: 2026,
    };
    let mut preview = Preview::start(&store, options, 0).unwrap();
    let _ = preview.rebuild();
    (dir, store, preview)
}

#[test]
fn test_preview_serves_on_localhost() {
    let (_dir, _store, mut preview) = started(&[]);
    assert!(preview.address().ip().is_loopback());
    assert_eq!(preview.state().build, 1);
    let home = get(&mut preview, "/");
    assert!(home.starts_with("HTTP/1.1 200"), "{home}");
    assert!(
        home.contains("Ada Example") && home.contains(BUILD_PATH),
        "{home}"
    );
    assert!(
        home.to_ascii_lowercase()
            .contains("x-content-type-options: nosniff")
    );
    assert!(get(&mut preview, "/nowhere/").starts_with("HTTP/1.1 404"));
}

#[test]
fn test_preview_refuses_other_hosts_and_methods() {
    let (_dir, _store, mut preview) = started(&[]);
    let port = preview.address().port();
    let rebound = request(&mut preview, "GET", "/", &format!("evil.example:{port}"));
    assert!(rebound.starts_with("HTTP/1.1 403") && !rebound.contains("Ada Example"));
    let host = format!("localhost:{port}");
    let refused = request(&mut preview, "POST", "/", &host);
    assert!(refused.starts_with("HTTP/1.1 405"), "{refused}");
    assert!(
        refused.to_ascii_lowercase().contains("allow: get, head"),
        "{refused}"
    );
    let head = request(&mut preview, "HEAD", "/", &host);
    assert!(
        head.starts_with("HTTP/1.1 200") && !head.contains("<script"),
        "{head}"
    );
}

#[test]
fn test_preview_start_fails_when_the_port_is_taken() {
    let (_dir, store) = crate::testing::folder();
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let options = Options {
        pdfs: false,
        year: 2026,
    };
    let Err(err) = Preview::start(&store, options, port) else {
        panic!("served on a port in use");
    };
    assert!(
        err.to_string().contains(&format!("127.0.0.1:{port}")),
        "{err}"
    );
}

#[test]
fn test_preview_rebuild_reports_a_failed_first_build_on_the_page() {
    let (_dir, _store, mut preview) = started(&[("site/pages/broken.md", "{{ nope.deeper }}\n")]);
    let state = preview.state().clone();
    assert_eq!(state.build, 0);
    assert!(state.error.is_some_and(|err| err.contains("broken.md")));
    let page = get(&mut preview, "/");
    assert!(
        page.starts_with("HTTP/1.1 404") && page.contains(BUILD_PATH),
        "{page}"
    );
}

#[test]
fn test_preview_step_does_not_rebuild_when_nothing_changed() {
    let (_dir, _store, mut preview) = started(&[]);
    assert!(preview.step().unwrap().is_none());
    let again = preview.rebuild().unwrap();
    assert_eq!(again.written, crate::site::write::Written::default());
    assert_eq!(
        preview.state().build,
        1,
        "a build that changed nothing keeps its number"
    );
}

#[test]
fn test_preview_rebuilds_on_a_change_and_keeps_the_last_good_build() {
    let (_dir, store, mut preview) = started(&[]);
    put(&store, "site/pages/news-of-the-lab.md", "# Fresh\n");
    let outcome = preview.step().unwrap();
    assert!(outcome.is_some_and(|built| built.is_ok()));
    assert_eq!(preview.state().build, 2);
    assert!(get(&mut preview, "/news-of-the-lab/").contains("<h1>Fresh</h1>"));
    let moved = get(&mut preview, "/news-of-the-lab").to_ascii_lowercase();
    assert!(moved.starts_with("http/1.1 301") && moved.contains("location: /news-of-the-lab/"));
    put(&store, "site/pages/broken.md", "{{ nope.deeper }}\n");
    let outcome = preview.step().unwrap();
    assert!(outcome.is_some_and(|built| built.is_err()));
    let state = preview.state().clone();
    assert_eq!(state.build, 2, "{state:?}");
    assert!(state.error.is_some_and(|err| err.contains("broken.md")));
    assert!(
        get(&mut preview, "/news-of-the-lab/").contains("<h1>Fresh</h1>"),
        "still served"
    );
}

//! Tests for copying static files, the private-detail check and the
//! manifest-kept output folder.

use super::*;

/// `files` from `(path, text)` pairs.
fn files(pairs: &[(&str, &str)]) -> Files {
    pairs
        .iter()
        .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()))
        .collect()
}

/// The files under `dir`, relative to it, sorted.
fn listing(dir: &Path) -> Vec<String> {
    let mut found = Files::new();
    add_static(dir, &mut found).unwrap();
    found.into_keys().collect()
}

#[test]
fn test_add_static_copies_files_but_not_links_or_hidden_ones() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("images/small")).unwrap();
    std::fs::write(dir.path().join("CNAME"), "example.org").unwrap();
    std::fs::write(dir.path().join("images/small/me.jpg"), [0xff, 0xd8]).unwrap();
    std::fs::write(dir.path().join(".DS_Store"), "x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", dir.path().join("host")).unwrap();
    assert_eq!(listing(dir.path()), ["CNAME", "images/small/me.jpg"]);
    let mut found = Files::new();
    add_static(&dir.path().join("missing"), &mut found).unwrap();
    assert!(found.is_empty());
}

#[test]
fn test_check_private_names_the_file_that_would_publish_a_secret() {
    let site = files(&[
        ("index.html", "<p>hi</p>"),
        ("cv/index.html", "call 555-0100"),
    ]);
    let err = check_private(&site, &["555-0100", ""], "")
        .unwrap_err()
        .to_string();
    assert!(err.contains("cv/index.html"), "{err}");
    assert!(check_private(&site, &["nowhere", " "], "").is_ok());
    let public = r#"{"org": "Call 555-0100 University"}"#;
    assert!(
        check_private(&site, &["555-0100"], public).is_ok(),
        "already public"
    );
    let mut binary = Files::new();
    binary.insert("me.jpg".into(), vec![0xff, 0xfe, b'5', b'5', b'5']);
    assert!(
        check_private(&binary, &["555"], "").is_ok(),
        "binary files are not text"
    );
}

#[test]
fn test_sync_writes_then_changes_only_what_changed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("site");
    let first = files(&[("index.html", "a"), ("news/index.html", "b")]);
    assert_eq!(
        sync(&out, &first).unwrap(),
        Written {
            changed: 2,
            removed: 0
        }
    );
    assert_eq!(
        std::fs::read_to_string(out.join(MANIFEST)).unwrap(),
        "index.html\nnews/index.html\n"
    );
    assert_eq!(sync(&out, &first).unwrap(), Written::default());
    let second = files(&[("index.html", "a2")]);
    assert_eq!(
        sync(&out, &second).unwrap(),
        Written {
            changed: 1,
            removed: 1
        }
    );
    assert!(!out.join("news").exists(), "the empty folder goes too");
}

#[test]
fn test_sync_never_touches_files_it_did_not_write() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    std::fs::create_dir(out.join(".git")).unwrap();
    sync(out, &files(&[("index.html", "a")])).unwrap();
    std::fs::write(out.join("README.md"), "mine").unwrap();
    sync(out, &files(&[("about/index.html", "b")])).unwrap();
    assert!(out.join(".git").is_dir() && out.join("README.md").exists());
    assert!(!out.join("index.html").exists());
}

#[test]
fn test_sync_refuses_a_folder_of_someone_elses() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "theirs").unwrap();
    let err = sync(dir.path(), &files(&[("index.html", "ours")]))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("did not write") && err.contains("index.html"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("index.html")).unwrap(),
        "theirs"
    );
}

#[test]
fn test_sync_refuses_paths_that_leave_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("site");
    for bad in ["../escape.html", "/etc/x", ""] {
        assert!(sync(&out, &files(&[(bad, "x")])).is_err(), "{bad}");
    }
    assert!(!dir.path().join("escape.html").exists());
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join(MANIFEST), "../outside.txt\n").unwrap();
    std::fs::write(dir.path().join("outside.txt"), "keep").unwrap();
    assert!(sync(&out, &files(&[("index.html", "a")])).is_err());
    assert!(
        dir.path().join("outside.txt").exists(),
        "a tampered manifest removes nothing outside"
    );
}

#[test]
fn test_sync_refuses_to_replace_a_file_of_yours_after_the_first_build() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    sync(out, &files(&[("index.html", "a")])).unwrap();
    std::fs::write(out.join("CNAME"), "mine.example").unwrap();
    let err = sync(out, &files(&[("index.html", "a"), ("CNAME", "theirs")]))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("CNAME") && err.contains("did not write"),
        "{err}"
    );
    assert_eq!(
        std::fs::read_to_string(out.join("CNAME")).unwrap(),
        "mine.example"
    );
    let same = files(&[("index.html", "a"), ("CNAME", "mine.example")]);
    assert!(sync(out, &same).is_ok(), "the same bytes are no loss");
}

#[cfg(unix)]
#[test]
fn test_sync_never_writes_or_removes_through_a_link_or_a_hidden_name() {
    let dir = tempfile::tempdir().unwrap();
    let (out, elsewhere) = (dir.path().join("site"), dir.path().join("elsewhere"));
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("x.html"), "keep").unwrap();
    sync(&out, &files(&[("index.html", "a")])).unwrap();
    std::os::unix::fs::symlink(&elsewhere, out.join("cv")).unwrap();
    let err = sync(&out, &files(&[("index.html", "a"), ("cv/x.html", "b")])).unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
    std::fs::write(out.join(MANIFEST), "index.html\ncv/x.html\n.git/HEAD\n").unwrap();
    assert!(sync(&out, &files(&[("index.html", "a")])).is_err());
    assert_eq!(
        std::fs::read_to_string(elsewhere.join("x.html")).unwrap(),
        "keep"
    );
    for hidden in [".git/config", ".github/workflows/x.yml"] {
        assert!(sync(&out, &files(&[(hidden, "x")])).is_err(), "{hidden}");
    }
}

#[test]
fn test_sync_writes_the_hidden_files_a_host_needs() {
    let dir = tempfile::tempdir().unwrap();
    let site = files(&[(".nojekyll", ""), (".well-known/security.txt", "x")]);
    assert_eq!(sync(dir.path(), &site).unwrap().changed, 2);
    assert!(dir.path().join(".well-known/security.txt").exists());
}

#[test]
fn test_check_private_sees_through_case_escapes_and_quotes() {
    let secrets = ["St Mary's Rd & Co", "Ada@Example.org", "Flat [2]\nLeeds"];
    for page in [
        "st mary&#39;s rd &amp; co",
        "St Mary’s Rd &amp; Co",
        "write to ADA@EXAMPLE.ORG",
        "Flat &#91;2&#93;&#10;Leeds",
    ] {
        let site = files(&[("index.html", page)]);
        assert!(check_private(&site, &secrets, "").is_err(), "{page}");
    }
}

#[test]
fn test_sync_keeps_a_folder_still_in_use() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    sync(
        out,
        &files(&[("news/index.html", "b"), ("news/old.html", "c")]),
    )
    .unwrap();
    assert_eq!(
        sync(out, &files(&[("news/index.html", "b")]))
            .unwrap()
            .removed,
        1
    );
    assert!(
        out.join("news/index.html").exists(),
        "a folder still in use stays"
    );
}

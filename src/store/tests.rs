//! Tests for reading and writing a data folder.

use std::fs;

use super::*;
use crate::model::Section;
use crate::schema;
use crate::testing::{folder, put};

/// The problems `store` reports, as text.
fn problems(store: &Store) -> Vec<String> {
    store
        .diagnose()
        .problems
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Writes `text` to `rel` in `store`, last modified `secs` after 1970.
fn written_at(store: &Store, rel: &str, text: &str, secs: u64) {
    put(store, rel, text);
    let path = store.path(rel);
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn test_data_time_is_the_newest_data_file_never_private_yml() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    written_at(&store, "private.yml", "phone: 1\n", 3_000);
    assert_eq!(store.data_time(), None, "private.yml is not the CV");
    written_at(&store, "profile.yml", "name: A\n", 1_000);
    assert_eq!(
        store.data_time(),
        Some(1_000),
        "a newer private.yml does not count"
    );
    written_at(&store, "templates/long.tex.j2", "x", 2_000);
    assert_eq!(store.data_time(), Some(2_000));
    written_at(&store, "sections/skills.yml", "x", 2_500);
    written_at(&store, "out/old.pdf", "x", 9_000);
    assert_eq!(store.data_time(), Some(2_500), "out/ is not data");
}

#[test]
fn test_diagnose_missing_folder() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("nope"));
    let text = problems(&store);
    assert_eq!(text.len(), 1);
    assert!(
        text[0].ends_with("does not exist; create it with `vitae init`"),
        "{text:?}"
    );
    assert!(store.load().is_err());
}

#[test]
fn test_diagnose_minimal_folder_is_clean() {
    let (_dir, store) = folder();
    assert_eq!(problems(&store), Vec::<String>::new());
    let loaded = store.load().unwrap();
    assert_eq!(loaded.cv.profile.name, "Ada Example");
    assert_eq!(loaded.settings, Settings::default());
}

#[test]
fn test_diagnose_missing_profile_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let text = problems(&Store::new(dir.path()));
    assert_eq!(text, ["profile.yml: is missing; every CV needs a name"]);
}

#[test]
fn test_blank_and_comment_only_files_are_empty_sections() {
    let (_dir, store) = folder();
    put(&store, employment::FILE, "");
    put(&store, teaching::FILE, "# nothing yet\n\n");
    let loaded = store.load().unwrap();
    assert_eq!(loaded.cv.employment, []);
    assert_eq!(loaded.cv.teaching, []);
}

#[test]
fn test_parse_errors_name_file_and_line_and_block_load() {
    let (_dir, store) = folder();
    put(
        &store,
        employment::FILE,
        "- title: T\n  org: O\n  start: 2020\n  boss: X\n",
    );
    put(&store, SETTINGS_FILE, "[cv]\nrecent = 1\n");
    let text = problems(&store);
    assert_eq!(text.len(), 2, "{text:?}");
    assert!(
        text[0].starts_with("employment.yml: [0]: unknown field `boss`")
            || text[0].contains("line 4"),
        "{text:?}"
    );
    assert!(text[1].starts_with("vitae.toml:"), "{text:?}");
    let err = store.load().unwrap_err().to_string();
    assert!(err.starts_with("2 problems in the data folder"), "{err}");
}

#[test]
fn test_missing_ids_are_assigned_with_a_warning() {
    let (_dir, store) = folder();
    put(
        &store,
        employment::FILE,
        "- title: Engineer\n  org: Acme\n  start: 2020\n",
    );
    let loaded = store.load().unwrap();
    assert_eq!(loaded.cv.employment[0].id, "engineer-2020");
    let text: Vec<String> = loaded.problems.iter().map(ToString::to_string).collect();
    assert_eq!(
        text,
        ["warning: data folder: 1 entries have no id yet; `vitae fmt` writes them"]
    );
}

#[test]
fn test_bib_problems_are_collected() {
    let (_dir, store) = folder();
    put(&store, bib::FILE, "@article{k, title={T}, year={2020}}\n");
    assert_eq!(
        problems(&store),
        ["publications.bib [k] author: is missing"]
    );
}

#[test]
fn test_custom_sections_are_read_sorted_and_named() {
    let (_dir, store) = folder();
    put(
        &store,
        "sections/skills.yml",
        "title: Skills\nlayout: list\n",
    );
    put(
        &store,
        "sections/honors.yml",
        "title: Honors\nlayout: list\n",
    );
    put(&store, "sections/notes.txt", "ignored");
    let loaded = store.load().unwrap();
    let names: Vec<&str> = loaded.cv.custom.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["honors", "skills"]);
    assert_eq!(
        Section::parse("skills", &loaded.cv).unwrap(),
        Section::Custom("skills".into())
    );
}

#[test]
fn test_bad_custom_sections_are_problems() {
    let (_dir, store) = folder();
    put(&store, "sections/empty.yml", "# todo\n");
    put(&store, "sections/bad.yml", "title: X\nlayout: grid\n");
    put(
        &store,
        "sections/talks.yml",
        "title: Talks\nlayout: list\nafter: hobbies\n",
    );
    let text = problems(&store);
    assert_eq!(text.len(), 4, "{text:?}");
    assert!(
        text[0].starts_with("sections/bad.yml: layout: unknown variant `grid`"),
        "{text:?}"
    );
    assert_eq!(
        text[1],
        "sections/empty.yml: is empty; it needs at least `title` and `layout`"
    );
    assert_eq!(
        text[2],
        "sections/talks.yml name: `talks` is a built-in section; rename the file"
    );
    assert_eq!(
        text[3],
        "sections/talks.yml after: `hobbies` names no other section"
    );
}

#[test]
fn test_save_then_load_round_trips_and_writes_headers() {
    let (_dir, store) = folder();
    put(
        &store,
        employment::FILE,
        "- title: Engineer\n  org: Acme\n  start: 2020\n",
    );
    put(
        &store,
        "sections/skills.yml",
        "title: Skills\nlayout: categories\nentries:\n- label: L\n  items: [Rust]\n",
    );
    let loaded = store.load().unwrap();
    let lock = store.lock().unwrap();
    let changed = store.save(&lock, &loaded.cv).unwrap();
    assert!(changed.contains(&employment::FILE.to_owned()));
    let text = fs::read_to_string(store.path(employment::FILE)).unwrap();
    assert!(text.starts_with("# yaml-language-server: $schema=.schema/employment.json\n"));
    assert!(text.contains("- id: engineer-2020\n"));
    let section = fs::read_to_string(store.path("sections/skills.yml")).unwrap();
    assert!(section.starts_with("# yaml-language-server: $schema=../.schema/section.json\n"));
    assert!(store.path(".schema/employment.json").exists());
    let reloaded = store.load().unwrap();
    assert_eq!(reloaded.cv, loaded.cv);
    assert_eq!(reloaded.problems, []);
    assert_eq!(
        store.save(&lock, &reloaded.cv).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn test_write_text_reports_change_and_creates_folders() {
    let (_dir, store) = folder();
    let lock = store.lock().unwrap();
    assert!(store.write_text(&lock, "a/b/c.txt", "one").unwrap());
    assert!(!store.write_text(&lock, "a/b/c.txt", "one").unwrap());
    assert!(store.write_text(&lock, "a/b/c.txt", "two").unwrap());
    assert_eq!(fs::read_to_string(store.path("a/b/c.txt")).unwrap(), "two");
}

#[test]
fn test_write_schemas_writes_every_schema() {
    let (_dir, store) = folder();
    store.write_schemas(&store.lock().unwrap()).unwrap();
    for name in schema::NAMES {
        assert!(store.path(&schema::path(name)).exists(), "{name}");
    }
}

#[test]
fn test_private_missing_blank_present_and_bad() {
    let (_dir, store) = folder();
    assert_eq!(store.load_private().unwrap(), None);
    put(&store, private::FILE, "# none\n");
    assert_eq!(store.load_private().unwrap(), Some(Private::default()));
    let private = Private {
        phone: Some("555-0100".into()),
        ..Private::default()
    };
    store
        .save_private(&store.lock().unwrap(), &private)
        .unwrap();
    assert_eq!(store.load_private().unwrap(), Some(private));
    put(&store, private::FILE, "fax: 1\n");
    assert!(
        store
            .load_private()
            .unwrap_err()
            .to_string()
            .contains("private.yml")
    );
}

#[test]
fn test_lock_can_be_taken_again_after_drop() {
    let (_dir, store) = folder();
    let lock = store.lock().unwrap();
    drop(lock);
    let _again = store.lock().unwrap();
    assert!(store.path(LOCK_FILE).exists());
}

#[test]
fn test_badly_named_section_file_is_a_problem() {
    let (_dir, store) = folder();
    put(&store, "sections/My Skills.yml", "title: S\nlayout: list\n");
    let text = problems(&store);
    assert_eq!(text.len(), 1);
    assert!(
        text[0].starts_with("sections/My Skills.yml: `My Skills` is not a section name"),
        "{text:?}"
    );
}

#[test]
fn test_is_blank() {
    assert!(is_blank(""));
    assert!(is_blank("  \n# x\n\t# y"));
    assert!(!is_blank("# x\na: 1"));
}

#[test]
fn test_lock_excludes_a_second_holder() {
    let (_dir, store) = folder();
    let _held = store.lock().unwrap();
    let other = File::options()
        .write(true)
        .open(store.path(LOCK_FILE))
        .unwrap();
    assert!(matches!(
        other.try_lock(),
        Err(fs::TryLockError::WouldBlock)
    ));
}

#[test]
fn test_lock_on_missing_folder_says_init() {
    let dir = tempfile::tempdir().unwrap();
    let err = Store::new(dir.path().join("nope"))
        .lock()
        .unwrap_err()
        .to_string();
    assert!(err.contains("vitae init"), "{err}");
}

#[test]
fn test_section_read_error_is_not_called_empty() {
    let (_dir, store) = folder();
    fs::create_dir_all(store.path("sections/skills.yml")).unwrap();
    let text = problems(&store);
    assert_eq!(text.len(), 1, "{text:?}");
    assert!(!text[0].contains("is empty"), "{text:?}");
}

#[test]
fn test_content_problems_skip_only_unreadable_files() {
    let (_dir, store) = folder();
    put(&store, profile::FILE, "name: [\n");
    put(
        &store,
        employment::FILE,
        "- id: a\n  title: ''\n  org: O\n  start: 2020\n",
    );
    put(
        &store,
        bib::FILE,
        "@article{k, title={T}, year={2020}}\n@article{r, title={R}, author={A B}, year={2020}, cvreview={true}}\n",
    );
    let text = problems(&store);
    assert!(text[0].starts_with("profile.yml: "), "{text:?}");
    assert!(
        text.contains(&"employment.yml [a] title: must not be empty".to_owned()),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|t| t.starts_with("warning: publications.bib [r]")),
        "{text:?}"
    );
    assert!(
        !text.iter().any(|t| t.starts_with("profile.yml name")),
        "{text:?}"
    );
}

#[test]
fn test_unclaimed_yaml_files_are_warnings() {
    let (_dir, store) = folder();
    put(&store, "awards.yml", "- x\n");
    put(&store, "notes.txt", "fine");
    put(&store, "sections/skills.yaml", "title: S\nlayout: list\n");
    assert_eq!(store.unclaimed(), ["awards.yml", "sections/skills.yaml"]);
    let text = problems(&store);
    assert!(
        text.contains(&"warning: awards.yml: is not a vitae file and is ignored".to_owned()),
        "{text:?}"
    );
}

#[test]
fn test_a_retired_talks_file_says_where_talks_went() {
    let (_dir, store) = folder();
    put(&store, RETIRED_TALKS, "talks: []\n");
    let text = problems(&store);
    let expected = "warning: presentations.yml: is ignored: talks are in publications.bib now, \
                    with `keywords = {talk}`";
    assert!(text.contains(&expected.to_owned()), "{text:?}");
}

#[test]
fn test_write_text_keeps_permissions_and_follows_symlinks() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, store) = folder();
    let elsewhere = dir.path().join("real.bib");
    fs::write(&elsewhere, "old").unwrap();
    fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o644)).unwrap();
    std::os::unix::fs::symlink(&elsewhere, store.path("publications.bib")).unwrap();
    store
        .write_text(&store.lock().unwrap(), "publications.bib", "new")
        .unwrap();
    assert!(
        fs::symlink_metadata(store.path("publications.bib"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "new");
    assert_eq!(
        fs::metadata(&elsewhere).unwrap().permissions().mode() & 0o777,
        0o644
    );
}

#[test]
fn test_unreadable_bib_and_sections_are_problems() {
    let (_dir, store) = folder();
    fs::create_dir(store.path(bib::FILE)).unwrap();
    put(&store, custom::DIR, "not a folder");
    let text = problems(&store);
    assert_eq!(text.len(), 2, "{text:?}");
    assert!(text[0].starts_with("publications.bib: "), "{text:?}");
    assert!(text[1].starts_with("sections: "), "{text:?}");
}

#[test]
fn test_write_text_new_files_get_usual_mode_and_private_stays_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, store) = folder();
    let lock = store.lock().unwrap();
    store.write_text(&lock, "a.yml", "x").unwrap();
    store
        .write_text(&lock, private::FILE, "phone: x\n")
        .unwrap();
    fs::write(dir.path().join("b"), "x").unwrap();
    let mode = |p: &str| {
        fs::metadata(dir.path().join(p))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode("a.yml"), mode("b"));
    assert_eq!(mode(private::FILE), 0o600);
}

#[test]
fn test_save_file_writes_one_file_and_refuses_others() {
    let (_dir, store) = folder();
    put(
        &store,
        employment::FILE,
        "- title: Engineer\n  org: Acme\n  start: 2020\n",
    );
    put(&store, news::FILE, "# a comment kept\n[]\n");
    let loaded = store.load().unwrap();
    let lock = store.lock().unwrap();
    assert!(
        store
            .save_file(&lock, &loaded.cv, employment::FILE)
            .unwrap()
    );
    let news = fs::read_to_string(store.path(news::FILE)).unwrap();
    assert_eq!(news, "# a comment kept\n[]\n");
    let err = store.save_file(&lock, &loaded.cv, "notes.yml").unwrap_err();
    assert_eq!(err.to_string(), "`notes.yml` is not a CV file");
}

#[test]
fn test_validate_reports_errors_made_in_memory() {
    let (_dir, store) = folder();
    let mut loaded = store.load().unwrap();
    loaded.validate().unwrap();
    loaded.cv.profile.name = " ".into();
    let err = loaded.validate().unwrap_err().to_string();
    assert!(err.contains("profile.yml"), "{err}");
}

#[test]
fn test_settings_error_names_the_place_not_the_line() {
    let (_dir, store) = crate::testing::with_profile("name: A\n");
    let settings = "[openalex]\napikey = \"SECRET-KEY-123\"\n";
    std::fs::write(store.path(crate::config::SETTINGS_FILE), settings).unwrap();
    let err = store.settings().unwrap_err().to_string();
    assert!(!err.contains("SECRET-KEY-123"), "{err}");
    assert!(
        err.contains("line 2, column 1: unknown field `apikey`"),
        "{err}"
    );
}

#[test]
fn test_private_error_names_the_place_not_the_value() {
    let (_dir, store) = crate::testing::with_profile("name: A\n");
    std::fs::write(
        store.path("private.yml"),
        "phone: '1'\naddress: 1 Secret Street\n",
    )
    .unwrap();
    let err = store.load_private().unwrap_err().to_string();
    assert!(!err.contains("Secret Street"), "{err}");
    assert!(err.contains("line 2, column"), "{err}");
}

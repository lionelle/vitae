//! Tests for changes as a whole: `fmt`, new sections, adds, updates and
//! ends that write only their own file, semesters, publications by hand and
//! by DOI (repeated keys and DOIs), and validation before anything is
//! written.

use super::*;
use crate::edit::fields::object;

/// A data folder with a profile and an employment entry without an id.
fn folder() -> (tempfile::TempDir, Store) {
    let (dir, store) = crate::testing::folder();
    let employment = "- title: Engineer\n  org: Acme\n  start: 2020\n";
    std::fs::write(store.path("employment.yml"), employment).unwrap();
    (dir, store)
}

/// A request for a categories section called `name`.
fn request(name: &str) -> NewSection {
    NewSection {
        name: name.into(),
        title: "Skills".into(),
        layout: Layout::Categories,
        forms: vec![],
        after: Some("teaching".into()),
    }
}

#[test]
fn test_format_writes_ids_then_is_idempotent() {
    let (_dir, store) = folder();
    let changed = format(&store).unwrap();
    assert!(changed.contains(&"employment.yml".to_owned()));
    let text = std::fs::read_to_string(store.path("employment.yml")).unwrap();
    assert!(text.contains("id: engineer-2020"));
    assert_eq!(format(&store).unwrap(), Vec::<String>::new());
}

#[test]
fn test_format_refuses_folder_with_errors() {
    let (_dir, store) = folder();
    std::fs::write(store.path("grants.yml"), "items: 3\n").unwrap();
    assert!(format(&store).is_err());
    let text = std::fs::read_to_string(store.path("grants.yml")).unwrap();
    assert_eq!(text, "items: 3\n");
}

#[test]
fn test_format_missing_folder_says_init() {
    let dir = tempfile::tempdir().unwrap();
    let err = format(&Store::new(dir.path().join("x")))
        .unwrap_err()
        .to_string();
    assert!(err.contains("vitae init"), "{err}");
}

#[test]
fn test_new_section_creates_file_with_defaults() {
    let (_dir, store) = folder();
    let changed = new_section(&store, request("skills")).unwrap();
    assert_eq!(changed.files, ["sections/skills.yml"]);
    assert_eq!(changed.section, "skills");
    let loaded = store.load().unwrap();
    let section = &loaded.cv.custom[0];
    assert_eq!(section.forms, [Form::Long]);
    assert_eq!(section.after.as_deref(), Some("teaching"));
}

#[test]
fn test_new_section_stores_canonical_after() {
    let (_dir, store) = folder();
    let talks = NewSection {
        after: Some("Talks".into()),
        ..request("skills")
    };
    new_section(&store, talks).unwrap();
    let after = store.load().unwrap().cv.custom[0].after.clone();
    assert_eq!(after.as_deref(), Some("presentations"));
}

#[test]
fn test_new_section_refuses_taken_names_bad_names_and_bad_after() {
    let (_dir, store) = folder();
    new_section(&store, request("skills")).unwrap();
    for (name, expected) in [
        ("skills", "already a section `skills`"),
        ("talks", "already a section `talks`"),
        ("Bad Name", "not a section name"),
    ] {
        let err = new_section(&store, request(name)).unwrap_err().to_string();
        assert!(err.contains(expected), "{err}");
    }
    let bad_after = NewSection {
        after: Some("hobbies".into()),
        ..request("tools")
    };
    assert!(new_section(&store, bad_after).is_err());
}

#[test]
fn test_new_section_keeps_given_forms() {
    let (_dir, store) = folder();
    let both = NewSection {
        forms: vec![Form::Short, Form::Resume],
        ..request("skills")
    };
    new_section(&store, both).unwrap();
    assert_eq!(
        store.load().unwrap().cv.custom[0].forms,
        [Form::Short, Form::Resume]
    );
}

/// The text of `file` in `store`.
fn read(store: &Store, file: &str) -> String {
    std::fs::read_to_string(store.path(file)).unwrap()
}

#[test]
fn test_add_writes_only_the_sections_file() {
    let (_dir, store) = folder();
    let fields = serde_json::json!({"title": "On Data", "url": "/news/", "source": "Gazette", "date": "2025-04"});
    let changed = add(&store, "story", object(fields)).unwrap();
    assert_eq!(
        changed,
        Changed {
            section: "news".into(),
            ids: vec!["data-2025".into()],
            files: vec!["news.yml".into()],
        }
    );
    assert!(read(&store, "news.yml").contains("id: data-2025"));
    assert!(!read(&store, "employment.yml").contains("id:"));
    assert_eq!(store.load().unwrap().cv.news.len(), 1);
}

#[test]
fn test_add_talk_appends_an_unpublished_entry_to_the_bib() {
    let (_dir, store) = folder();
    let talk = serde_json::json!({"type": "Panelist", "title": "On Data", "eventtitle": "Expo", "date": "2025-04-02"});
    let changed = add(&store, "talk", object(talk)).unwrap();
    assert_eq!(
        changed,
        Changed {
            section: "presentations".into(),
            ids: vec!["panelist2025data".into()],
            files: vec!["publications.bib".into()],
        }
    );
    let text = read(&store, "publications.bib");
    assert!(
        text.starts_with("@unpublished{panelist2025data,\n  keywords "),
        "{text}"
    );
    assert!(
        text.contains(" = {talk},") && text.contains(" = {2025-04-02},"),
        "{text}"
    );
    let cv = store.load().unwrap().cv;
    assert_eq!((cv.talks.len(), cv.publications.len()), (1, 0));
}

#[test]
fn test_add_refuses_a_talk_kind_and_entries_in_the_wrong_section() {
    let (_dir, store) = folder();
    let refused = |section: &str, fields: serde_json::Value| {
        add(&store, section, object(fields))
            .unwrap_err()
            .to_string()
    };
    let kind =
        serde_json::json!({"kind": "journal", "title": "T", "eventtitle": "E", "date": 2025});
    assert_eq!(
        refused("talk", kind),
        "presentations: a talk has no `kind`; its `type` says what it was"
    );
    let untalked =
        serde_json::json!({"keywords": "panel", "title": "T", "eventtitle": "E", "date": 2025});
    assert_eq!(
        refused("talk", untalked),
        "presentations: the new entry: a talk's `keywords` must include `talk`"
    );
    let paper =
        serde_json::json!({"keywords": "Talk", "title": "T", "author": "A B", "date": 2025});
    assert_eq!(
        refused("paper", paper),
        "publications: the new entry: its `keywords` include `talk`, which makes it a talk"
    );
}

/// A folder with one paper (`example2024data`, in `Proc`) and one talk
/// (`example2025talks`).
fn paper_and_talk() -> (tempfile::TempDir, Store) {
    let (dir, store) = folder();
    let paper = serde_json::json!({"kind": "conference", "title": "On Data", "author": "Ada Example", "booktitle": "Proc", "date": 2024});
    add(&store, "paper", object(paper)).unwrap();
    let talk = serde_json::json!({"title": "On Talks", "author": "Ada Example", "eventtitle": "Expo", "date": 2025});
    add(&store, "talk", object(talk)).unwrap();
    (dir, store)
}

/// Setting `field` to `value`.
fn set(field: &str, value: &str) -> [Op; 1] {
    [Op::Set(field.into(), serde_json::json!(value))]
}

#[test]
fn test_update_needs_the_key_in_the_named_section() {
    let (_dir, store) = paper_and_talk();
    let wrong = update(&store, "talks", "example2024data", &set("note", "x"));
    assert_eq!(
        wrong.unwrap_err().to_string(),
        "no entry with id `example2024data` in presentations"
    );
    let wrong = update(&store, "papers", "example2025talks", &set("note", "x"));
    assert!(matches!(wrong, Err(Error::NotFound { .. })));
    let changed = update(&store, "talks", "example2025talks", &set("venue", "Town"));
    assert_eq!(changed.unwrap().section, "presentations");
    let kind = update(&store, "talks", "example2025talks", &set("kind", "journal"));
    assert!(
        kind.unwrap_err()
            .to_string()
            .contains("a talk has no `kind`")
    );
}

#[test]
fn test_update_of_keywords_moves_a_talk_to_the_papers() {
    let (_dir, store) = paper_and_talk();
    let unset = [Op::Unset("keywords".into())];
    let moved = update(&store, "talks", "example2025talks", &unset);
    assert_eq!(moved.unwrap().section, "publications");
    let cv = store.load().unwrap().cv;
    assert_eq!((cv.talks.len(), cv.publications.len()), (0, 2));
}

#[test]
fn test_update_of_keywords_moves_a_paper_to_the_talks() {
    let (_dir, store) = paper_and_talk();
    let moved = update(
        &store,
        "papers",
        "example2024data",
        &set("keywords", "talk"),
    );
    assert_eq!(moved.unwrap().section, "presentations");
    let cv = store.load().unwrap().cv;
    let keys: Vec<&str> = cv.talks.iter().map(|t| t.key.as_str()).collect();
    assert_eq!(keys, ["example2024data", "example2025talks"]);
    assert_eq!(
        (cv.talks[0].event.as_str(), cv.publications.len()),
        ("Proc", 0)
    );
}

#[test]
fn test_add_refuses_results_that_fail_check() {
    let (_dir, store) = folder();
    let blank = serde_json::json!({"title": "Dev", "org": " ", "start": 2021});
    let err = add(&store, "positions", object(blank))
        .unwrap_err()
        .to_string();
    assert!(err.contains("employment.yml"), "{err}");
    assert!(!read(&store, "employment.yml").contains("Dev"));
}

#[test]
fn test_add_news_writes_news_yml_and_refuses_unsafe_links() {
    let (_dir, store) = folder();
    let linked = |url: &str| {
        let fields = serde_json::json!({"title": "On Air", "url": url, "source": "Radio"});
        object(fields)
    };
    let changed = add(&store, "story", linked("https://example.org/on-air/")).unwrap();
    assert_eq!(changed.files, ["news.yml"]);
    let text = read(&store, "news.yml");
    assert!(text.starts_with("# yaml-language-server: $schema=.schema/news.json\n"));
    assert!(store.path(".schema/news.json").exists());
    let err = add(&store, "news", linked("javascript:alert(1)")).unwrap_err();
    assert!(err.to_string().contains("news.yml"), "{err}");
    assert_eq!(store.load().unwrap().cv.news.len(), 1);
}

#[test]
fn test_end_project_and_refuse_unsafe_links() {
    let (_dir, store) = folder();
    let project = |url: &str| {
        let links = serde_json::json!([{"label": "Docs", "url": url}]);
        object(serde_json::json!({"title": "Q Tool", "start": 2020, "links": links}))
    };
    let err = add(&store, "project", project("javascript:alert(1)")).unwrap_err();
    assert!(err.to_string().contains("links[0].url"), "{err}");
    let added = add(&store, "project", project("/q/docs/")).unwrap();
    assert_eq!(added.files, ["projects.yml"]);
    end(&store, "projects", &added.ids[0], Some(Date::Year(2024))).unwrap();
    let projects = store.load().unwrap().cv.projects;
    assert_eq!(projects[0].end, Some(Date::Year(2024)));
}

#[test]
fn test_update_and_end_change_one_entry() {
    let (_dir, store) = folder();
    let set = [Op::Set("location".into(), serde_json::json!("Boston"))];
    update(&store, "employment", "engineer-2020", &set).unwrap();
    end(&store, "jobs", "engineer-2020", Some(Date::Year(2024))).unwrap();
    let position = &store.load().unwrap().cv.employment[0];
    assert_eq!(position.location.as_deref(), Some("Boston"));
    assert_eq!(position.end, Some(Date::Year(2024)));
    let err = end(
        &store,
        "employment",
        "engineer-2020",
        Some(Date::Year(2019)),
    );
    assert!(err.unwrap_err().to_string().contains("is before start"));
}

#[test]
fn test_end_refuses_sections_without_end() {
    let (_dir, store) = folder();
    let err = end(&store, "education", "x", Some(Date::Year(2020))).unwrap_err();
    assert_eq!(
        err.to_string(),
        "education: entries have no end date to set"
    );
    let err = end(&store, "talks", "x", Some(Date::Year(2020))).unwrap_err();
    assert_eq!(
        err.to_string(),
        "presentations: entries have no end date to set"
    );
}

#[test]
fn test_add_semester_pushes_an_offering() {
    let (_dir, store) = folder();
    let course = "- title: Intro\n  school: Example U\n  cv_code: CS 1\n";
    std::fs::write(store.path("teaching.yml"), course).unwrap();
    let term = object(serde_json::json!({"term": "Fall 2026", "note": "online"}));
    add_semester(&store, "cs-1", term).unwrap();
    let bad = object(serde_json::json!({"term": "Autumn 2026"}));
    assert!(add_semester(&store, "cs-1", bad).is_err());
    let course = &store.load().unwrap().cv.teaching[0];
    assert_eq!(course.offerings.len(), 1);
    assert_eq!(course.offerings[0].note.as_deref(), Some("online"));
}

#[test]
fn test_add_and_update_publications_in_the_bib() {
    let (_dir, store) = folder();
    let paper = serde_json::json!({
        "kind": "conference", "title": "Testing Things", "author": "Example, Ada",
        "date": "2025-06", "booktitle": "Proc. Testing"
    });
    let changed = add(&store, "paper", object(paper)).unwrap();
    assert_eq!(changed.ids, ["example2025testing"]);
    assert_eq!(changed.files, ["publications.bib"]);
    let award = [Op::Set("award".into(), serde_json::json!("Best Paper"))];
    update(&store, "pubs", "example2025testing", &award).unwrap();
    let cv = store.load().unwrap().cv;
    assert_eq!(cv.publications[0].award.as_deref(), Some("Best Paper"));
    let err = end(
        &store,
        "papers",
        "example2025testing",
        Some(Date::Year(2026)),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "publications: entries have no end date to set"
    );
}

#[test]
fn test_add_publication_refuses_duplicate_key_and_leaves_file() {
    let (_dir, store) = folder();
    let paper = |key: &str| {
        object(serde_json::json!({
            "key": key, "title": "T", "author": "Ada Example", "date": "2020"
        }))
    };
    add(&store, "papers", paper("dup")).unwrap();
    let before = read(&store, "publications.bib");
    let err = add(&store, "papers", paper("dup")).unwrap_err().to_string();
    assert!(err.contains("dup"), "{err}");
    assert_eq!(read(&store, "publications.bib"), before);
}

#[test]
fn test_add_doi_fetches_then_refuses_it_again_without_asking() {
    use crate::fetch::recorded::Recorded;
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let venue = object(serde_json::json!({"venueshort": "ECCE 2024"}));
    let changed = add_doi(&store, &http, "papers", "10.5555/2024.1001", venue).unwrap();
    assert_eq!(changed.ids, ["example2024testing"]);
    let asked = http.asked.borrow().len();
    let again = add_doi(
        &store,
        &http,
        "papers",
        "doi:10.5555/2024.1001",
        Fields::new(),
    );
    let err = again.unwrap_err().to_string();
    let expected = "publications: 10.5555/2024.1001 is already there, as `example2024testing`";
    assert_eq!(err, expected);
    assert_eq!(http.asked.borrow().len(), asked);
}

#[test]
fn test_add_doi_refuses_other_sections_and_unknown_dois() {
    use crate::fetch::recorded::Recorded;
    let (_dir, store) = folder();
    let http = Recorded::default();
    let talk = add_doi(&store, &http, "talks", "10.5555/x", Fields::new()).unwrap_err();
    assert_eq!(
        talk.to_string(),
        "a DOI adds a paper, not an entry in presentations"
    );
    let missing = add_doi(&store, &http, "papers", "10.5555/none", Fields::new()).unwrap_err();
    assert!(matches!(missing, Error::External { .. }), "{missing}");
}

#[test]
fn test_add_bibtex_refuses_a_doi_added_twice_in_one_change() {
    let (_dir, store) = folder();
    let entry = "@misc{x, title={T}, author={A B}, year={2020}, doi={10.1/X}}";
    let other = "@misc{y, title={U}, author={A B}, year={2021}, doi={10.1/x}}";
    let entries = vec![
        (entry.to_owned(), Fields::new()),
        (other.to_owned(), Fields::new()),
    ];
    let err = add_bibtex(&store, entries).unwrap_err().to_string();
    assert!(err.contains("10.1/x is already there"), "{err}");
    assert!(!store.path("publications.bib").exists());
}

#[test]
fn test_change_add_bibtex_is_for_papers_only() {
    let (_dir, store) = folder();
    for (section, name) in [("news", "news"), ("talks", "presentations")] {
        let err = change(&store, section, Edit::AddBibtex(vec![])).unwrap_err();
        let expected = format!("a bug in vitae: {name}: BibTeX is for papers");
        assert_eq!(err.to_string(), expected);
    }
}

#[test]
fn test_update_refuses_an_id_already_taken() {
    let (_dir, store) = folder();
    let item = |title: &str| {
        object(serde_json::json!({"title": title, "url": "/news/", "source": "S", "date": 2020}))
    };
    add(&store, "news", item("First")).unwrap();
    add(&store, "news", item("Second")).unwrap();
    let rename = [Op::Set("id".into(), serde_json::json!("first-2020"))];
    let err = update(&store, "news", "second-2020", &rename).unwrap_err();
    assert!(err.to_string().contains("first-2020"), "{err}");
    let talk = serde_json::json!({"title": "T", "eventtitle": "E", "date": 2020});
    add(&store, "talks", object(talk)).unwrap();
    let paper = serde_json::json!({"title": "P", "author": "A B", "date": 2020});
    add(&store, "papers", object(paper)).unwrap();
    let rename = [Op::Set("key".into(), serde_json::json!("B2020p"))];
    let err = update(&store, "talks", "presentation2020t", &rename).unwrap_err();
    assert!(err.to_string().contains("more than one entry"), "{err}");
}

/// A `.bib` with two hand-written entries sharing a DOI, and a third.
const TWINS: &str = "@misc{a, title={A}, author={A B}, year={2020}, doi={10.1/x}}\n\
                     @misc{b, title={B}, author={A B}, year={2020}, doi={10.1/X}}\n\
                     @misc{c, title={C}, author={A B}, year={2021}}\n";

#[test]
fn test_repeated_dois_warn_and_only_new_repeats_are_refused() {
    let (_dir, store) = folder();
    std::fs::write(store.path("publications.bib"), TWINS).unwrap();
    let warnings = store.load().unwrap().problems;
    assert!(
        warnings.iter().any(|p| p.message == "has the DOI of `a`"),
        "{warnings:?}"
    );
    let award = [Op::Set("award".into(), serde_json::json!("Best"))];
    update(&store, "papers", "b", &award).unwrap();
    let copy = [Op::Set("doi".into(), serde_json::json!("10.1/x"))];
    let err = update(&store, "papers", "c", &copy)
        .unwrap_err()
        .to_string();
    assert!(err.contains("10.1/x is already there"), "{err}");
}

#[test]
fn test_add_paper_with_a_bad_key_is_invalid_and_leaves_file() {
    let (_dir, store) = folder();
    std::fs::write(store.path("publications.bib"), TWINS).unwrap();
    let paper =
        object(serde_json::json!({"key": "a b", "title": "T", "author": "A B", "date": "2020"}));
    let err = add(&store, "papers", paper).unwrap_err().to_string();
    assert!(err.contains("is not a citation key"), "{err}");
    assert_eq!(read(&store, "publications.bib"), TWINS);
}

#[test]
fn test_new_section_refuses_the_semester_name() {
    let (_dir, store) = folder();
    for name in ["semester", "semesters"] {
        let err = new_section(&store, request(name)).unwrap_err().to_string();
        assert!(
            err.contains("already a section") || err.contains("reserved"),
            "{err}"
        );
    }
}

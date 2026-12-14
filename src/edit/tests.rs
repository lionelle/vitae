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
    let talk = serde_json::json!({"type": "Panel", "title": "On Data", "event": "Expo", "date": "2025-04"});
    let changed = add(&store, "talk", object(talk)).unwrap();
    assert_eq!(
        changed,
        Changed {
            section: "presentations".into(),
            ids: vec!["data-2025".into()],
            files: vec!["presentations.yml".into()],
        }
    );
    assert!(read(&store, "presentations.yml").contains("id: data-2025"));
    assert!(!read(&store, "employment.yml").contains("id:"));
    assert_eq!(store.load().unwrap().cv.presentations.talks.len(), 1);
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
    let yaml = change(&store, "talks", Edit::AddBibtex(vec![])).unwrap_err();
    assert_eq!(
        yaml.to_string(),
        "a bug in vitae: presentations: BibTeX is for papers"
    );
}

#[test]
fn test_update_refuses_an_id_already_taken() {
    let (_dir, store) = folder();
    let talk = |title: &str| {
        object(serde_json::json!({"type": "Panel", "title": title, "event": "E", "date": 2020}))
    };
    add(&store, "talks", talk("First")).unwrap();
    add(&store, "talks", talk("Second")).unwrap();
    let rename = [Op::Set("id".into(), serde_json::json!("first-2020"))];
    let err = update(&store, "talks", "second-2020", &rename).unwrap_err();
    assert!(err.to_string().contains("first-2020"), "{err}");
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

//! Tests for `pubs import`/`sync`: matching works to the `.bib`, importing the
//! new ones for review, and previews that write nothing.

use super::*;
use crate::fetch::recorded::Recorded;
use crate::model::bib::PubKind;
use crate::prompt::script::Script;

/// A data folder for the made-up author A5000000001, whose `.bib` already
/// has two of their works: one by DOI, one by title and year.
fn folder() -> (tempfile::TempDir, Store) {
    let (dir, store) = crate::testing::with_profile("name: Ada Example\nopenalex: A5000000001\n");
    let bib = "@article{old, title={An Old Paper}, author={Ada Example}, year={2019}, doi={10.5555/2019.0042}}\n\
               @incollection{pair, title={Pair Programming in {Practice}}, author={Ada Example}, year={2018}}\n";
    std::fs::write(store.path("publications.bib"), bib).unwrap();
    (dir, store)
}

/// The titles of `works`.
fn titles(works: &[Work]) -> Vec<&str> {
    works.iter().map(|w| w.title.as_str()).collect()
}

#[test]
fn test_candidates_match_by_doi_and_title() {
    let (_dir, store) = folder();
    let candidates = candidates(&store, &Recorded::example_author(), None, None).unwrap();
    let existing: Vec<Option<&str>> = candidates.iter().map(|c| c.existing.as_deref()).collect();
    assert_eq!(existing, [None, None, None, Some("old"), Some("pair")]);
    let new = new_works(candidates);
    assert_eq!(
        titles(&new),
        [
            "Testing Things at Scale",
            "Feedback Loops in Large Courses",
            "A Workshop Report on Peer Review"
        ]
    );
}

#[test]
fn test_candidates_ignore_talks_with_a_work_title() {
    let (_dir, store) = folder();
    let talk = "@unpublished{talk, keywords={talk}, title={Testing Things at Scale}, \
                eventtitle={Expo}, year={2024}}\n";
    let bib = std::fs::read_to_string(store.path("publications.bib")).unwrap();
    std::fs::write(store.path("publications.bib"), format!("{bib}{talk}")).unwrap();
    let candidates = candidates(&store, &Recorded::example_author(), None, None).unwrap();
    let new = new_works(candidates);
    assert!(titles(&new).contains(&"Testing Things at Scale"), "{new:?}");
}

#[test]
fn test_candidates_skip_a_work_made_a_talk() {
    let (_dir, store) = folder();
    let talk = "@unpublished{moved, keywords={talk}, title={Testing at Scale, the Talk}, \
                eventtitle={Expo}, year={2024}, openalex={W4000000001}}\n";
    let bib = std::fs::read_to_string(store.path("publications.bib")).unwrap();
    std::fs::write(store.path("publications.bib"), format!("{bib}{talk}")).unwrap();
    let candidates = candidates(&store, &Recorded::example_author(), None, None).unwrap();
    let first = &candidates[0];
    assert_eq!(
        (first.work.title.as_str(), first.existing.as_deref()),
        ("Testing Things at Scale", Some("moved"))
    );
    assert_eq!(talk_of(&[], &first.work), None);
}

#[test]
fn test_candidates_need_an_author_id() {
    let (_dir, store) = folder();
    std::fs::write(store.path("profile.yml"), "name: Ada Example\n").unwrap();
    let err = candidates(&store, &Recorded::default(), None, None).unwrap_err();
    assert!(
        err.to_string().starts_with("no OpenAlex author id"),
        "{err}"
    );
}

#[test]
fn test_existing_by_openalex_id() {
    let mut work = Work::new(PubKind::Other, "Renamed since");
    work.openalex = Some("W9".into());
    let publications =
        bib::parse("@misc{k, title={Other}, author={A B}, year={2020}, openalex={W9}}\n")
            .publications;
    assert_eq!(existing(&publications, &work).as_deref(), Some("k"));
    work.openalex = Some("W8".into());
    assert_eq!(existing(&publications, &work), None);
}

/// Imports the example author's new works into a fresh folder; returns the
/// folder, the store and the keys added.
fn imported() -> (tempfile::TempDir, Store, Vec<String>) {
    let (dir, store) = folder();
    let http = Recorded::example_author();
    let works = new_works(candidates(&store, &http, None, None).unwrap());
    let changed = import(&store, &http, &works).unwrap();
    (dir, store, changed.ids)
}

#[test]
fn test_import_adds_new_works_marked_for_review() {
    let (_dir, store, keys) = imported();
    assert_eq!(
        keys,
        [
            "example2024testing",
            "sample2023feedback",
            "example2021workshop"
        ]
    );
    let cv = store.load().unwrap().cv;
    let added = &cv.publications[2..];
    assert!(added.iter().all(|p| p.review));
    let openalex: Vec<Option<&str>> = added.iter().map(|p| p.openalex.as_deref()).collect();
    assert_eq!(
        openalex,
        [
            Some("W4000000001"),
            Some("W4000000003"),
            Some("W4000000004")
        ]
    );
    let again = candidates(&store, &Recorded::example_author(), None, None).unwrap();
    assert_eq!(new_works(again), []);
}

#[test]
fn test_import_takes_doi_org_crossref_and_openalex_records() {
    let (_dir, store, _) = imported();
    let cv = store.load().unwrap().cv;
    let added = &cv.publications[2..];
    let venue = "Proceedings of the Example Conference on Computing Education";
    assert_eq!(added[0].venue.as_deref(), Some(venue));
    assert_eq!(added[0].date, Date::parse("2024-03").unwrap());
    assert_eq!(
        added[1].authors,
        ["Bo Sample", "Ada J. Example", "Example Lab"]
    );
    assert_eq!(
        (added[1].kind, added[2].kind),
        (PubKind::Journal, PubKind::Conference)
    );
    assert_eq!(
        added[2].venue.as_deref(),
        Some("Workshop on Example Things")
    );
}

#[test]
fn test_preview_writes_nothing() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let works = new_works(candidates(&store, &http, None, None).unwrap());
    let text = preview(&store, &http, &works).unwrap();
    assert_eq!(works.len(), 3);
    assert_eq!(text.matches("cvreview").count(), 3);
    assert!(
        text.starts_with("@inproceedings{example2024testing,"),
        "{text}"
    );
    assert_eq!(store.load().unwrap().cv.publications.len(), 2);
}

#[test]
fn test_bibtex_falls_back_to_openalex_without_doi_answer() {
    let mut work = Work::new(PubKind::Journal, "Lost DOI");
    work.doi = Some("10.5555/none".into());
    work.authors = vec!["Ada Example".into()];
    work.date = Some(Date::Year(2020));
    let entries = bibtex(&Recorded::default(), &[work]);
    let (text, fields) = &entries[0];
    assert!(text.starts_with("@article{new,"), "{text}");
    assert_eq!(fields["cvreview"], "true");
    assert!(!fields.contains_key("openalex"));
}

#[test]
fn test_select_keeps_picked_works_and_label() {
    let mut first = Work::new(PubKind::Journal, "One");
    first.venue = Some("J".into());
    first.date = Some(Date::Year(2020));
    let works = vec![first, Work::new(PubKind::Other, "Two")];
    assert_eq!(label(&works[0]), "One, J (2020)");
    assert_eq!(label(&works[1]), "Two");
    let picked = select(&mut Script::new(&["1"]), works).unwrap();
    assert_eq!(titles(&picked), ["Two"]);
    assert_eq!(select(&mut Script::default(), vec![]).unwrap(), []);
}

#[test]
fn test_existing_matches_title_within_a_year() {
    let publications =
        bib::parse("@misc{pre, title={Feedback Loops}, author={A B}, year={2022}}\n").publications;
    let work = |year| {
        let mut work = Work::new(PubKind::Journal, "Feedback loops.");
        work.date = Some(Date::Year(year));
        work
    };
    assert_eq!(existing(&publications, &work(2023)).as_deref(), Some("pre"));
    assert_eq!(existing(&publications, &work(2021)).as_deref(), Some("pre"));
    assert_eq!(existing(&publications, &work(2024)), None);
    let mut undated = work(2022);
    undated.date = None;
    assert_eq!(existing(&publications, &undated), None);
}

#[test]
fn test_bibtex_uses_openalex_record_when_doi_org_is_unusable() {
    let mut work = Work::new(PubKind::Journal, "From OpenAlex");
    work.doi = Some("10.5555/odd".into());
    work.authors = vec!["Ada Example".into()];
    work.date = Some(Date::Year(2020));
    let unreachable = Recorded::default().unreachable("https://doi.org/10.5555/odd");
    let untitled = Recorded::default().text(
        "https://doi.org/10.5555/odd",
        200,
        "@article{x, author={A B}, year={2020}}",
    );
    for http in [unreachable, untitled] {
        let (text, _) = &bibtex(&http, std::slice::from_ref(&work))[0];
        assert!(text.contains("From OpenAlex"), "{text}");
    }
}

#[test]
fn test_run_reports_nothing_new_and_needs_someone_to_select() {
    let (_dir, store, _) = imported();
    let http = Recorded::example_author();
    let options = Options::default();
    assert_eq!(
        run(&store, &http, None, &options).unwrap(),
        Outcome::NothingNew(5)
    );
    let select = Options {
        select: true,
        ..Options::default()
    };
    let err = run(&store, &http, None, &select).unwrap_err();
    assert_eq!(err.to_string(), "--select needs a terminal to ask at");
}

#[test]
fn test_run_previews_or_imports_the_picked_works() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let dry = Options {
        dry_run: true,
        ..Options::default()
    };
    let Outcome::Preview(_, text) = run(&store, &http, None, &dry).unwrap() else {
        panic!("not a preview");
    };
    assert_eq!(text.matches('@').count(), 3);
    let select = Options {
        select: true,
        ..Options::default()
    };
    let mut picks = Script::new(&["2"]);
    let Outcome::Imported(changed, works) = run(&store, &http, Some(&mut picks), &select).unwrap()
    else {
        panic!("nothing imported");
    };
    assert_eq!(
        (changed.ids.len(), works[0].title.as_str()),
        (1, "A Workshop Report on Peer Review")
    );
    let mut none = Script::new(&[""]);
    assert_eq!(
        run(&store, &http, Some(&mut none), &select).unwrap(),
        Outcome::NonePicked(2)
    );
}

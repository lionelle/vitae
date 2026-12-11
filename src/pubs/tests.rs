use std::collections::VecDeque;

use super::*;
use crate::fetch::recorded::Recorded;
use crate::model::bib::PubKind;

/// A data folder for the made-up author A5000000001, whose `.bib` already
/// has two of their works: one by DOI, one by title and year.
fn folder() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let profile = "name: Ada Example\nopenalex: A5000000001\n";
    std::fs::write(store.path("profile.yml"), profile).unwrap();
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

/// Picks options by index from a list of answers.
struct Picks(VecDeque<Vec<usize>>);

impl Ask for Picks {
    fn text(&mut self, _: &str, _: bool, _: &dyn Fn(&str) -> bool) -> Result<String> {
        Ok(String::new())
    }
    fn confirm(&mut self, _: &str) -> Result<bool> {
        Ok(false)
    }
    fn choose(&mut self, _: &str, _: &[String]) -> Result<usize> {
        Ok(0)
    }
    fn choose_many(&mut self, _: &str, _: &[String]) -> Result<Vec<usize>> {
        Ok(self.0.pop_front().unwrap_or_default())
    }
}

#[test]
fn test_select_keeps_picked_works_and_label() {
    let mut first = Work::new(PubKind::Journal, "One");
    first.venue = Some("J".into());
    first.date = Some(Date::Year(2020));
    let works = vec![first, Work::new(PubKind::Other, "Two")];
    assert_eq!(label(&works[0]), "One, J (2020)");
    assert_eq!(label(&works[1]), "Two");
    let picked = select(&mut Picks(VecDeque::from([vec![1]])), works).unwrap();
    assert_eq!(titles(&picked), ["Two"]);
    assert_eq!(select(&mut Picks(VecDeque::new()), vec![]).unwrap(), []);
}

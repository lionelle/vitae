//! Tests for citation and talk formatting.

use super::*;
use crate::model::bib;
use crate::rich::{Rich, Style};

/// The publications in a small `.bib`.
fn pubs() -> Vec<Publication> {
    let src = r"
@inproceedings{p1,
  title = {Does Spacing Help?}, author = {Ada Example and Jörg Müller and Lee Coauthor},
  booktitle = {Proceedings of SIGCSE}, venueshort = {SIGCSE 2025}, date = {2025-02},
  location = {Pittsburgh, PA}, eventdates = {Feb 26--Mar 1, 2025}, publisher = {ACM},
  pages = {43--49}, doi = {10.1145/1}, award = {Best Paper, SIGCSE 2025},
}
@incollection{p2,
  title = {Curricula}, author = {Sam Student and Ada Example}, booktitle = {The Handbook},
  editor = {Pat Editor and Kim Editor}, publisher = {Example Press}, chapter = {9},
  pages = {92--107}, year = {2026},
}
@article{p3,
  title = {A Journal Article}, author = {Ada Example}, journal = {Journal of Examples},
  volume = {12}, number = {3}, pages = {1--20}, year = {2018},
}
@inproceedings{p4,
  title = {Quizzes at Scale}, author = {Ada Example}, booktitle = {Proc. V. 2},
  pagetotal = {2}, year = {2024},
}
";
    let parsed = bib::parse(src);
    assert_eq!(parsed.problems, []);
    parsed.publications
}

/// The name to bold.
fn me() -> Vec<String> {
    vec!["Ada Example".to_owned()]
}

#[test]
fn test_full_proceedings_citation() {
    let rich = citation(&pubs()[0], &me(), Length::Full);
    assert_eq!(
        rich.to_plain(),
        "Best Paper, SIGCSE 2025. Ada Example, Jörg Müller, and Lee Coauthor. 2025. Does Spacing Help? \
         In Proceedings of SIGCSE (SIGCSE 2025), Feb 26–Mar 1, 2025, Pittsburgh, PA. ACM, 43–49. \
         https://doi.org/10.1145/1"
    );
    let styles: Vec<Style> = rich.0.iter().map(|s| s.style).collect();
    assert_eq!(styles[0], Style::Award);
    assert!(
        rich.0
            .iter()
            .any(|s| s.style == Style::Strong && s.text == "Ada Example")
    );
    assert!(
        rich.0
            .iter()
            .any(|s| s.style == Style::Emph && s.text == "Proceedings of SIGCSE")
    );
    assert_eq!(
        rich.0.last().unwrap().url.as_deref(),
        Some("https://doi.org/10.1145/1")
    );
}

#[test]
fn test_full_chapter_journal_and_page_count() {
    let all = pubs();
    let chapter = citation(&all[1], &me(), Length::Full).to_plain();
    assert_eq!(
        chapter,
        "Sam Student and Ada Example. 2026. Curricula. In The Handbook, Pat Editor and Kim Editor (Eds.). \
         Example Press, Chapter 9, 92–107."
    );
    let journal = citation(&all[2], &me(), Length::Full).to_plain();
    assert_eq!(
        journal,
        "Ada Example. 2018. A Journal Article. Journal of Examples, 12(3), 1–20."
    );
    let abstract_ = citation(&all[3], &me(), Length::Full).to_plain();
    assert_eq!(
        abstract_,
        "Ada Example. 2024. Quizzes at Scale. In Proc. V. 2. 2 pages."
    );
}

#[test]
fn test_brief_citation_uses_short_venue() {
    let all = pubs();
    let brief = citation(&all[0], &me(), Length::Brief).to_plain();
    assert_eq!(
        brief,
        "Best Paper, SIGCSE 2025. Ada Example, Jörg Müller, and Lee Coauthor. 2025. Does Spacing Help? SIGCSE 2025."
    );
    let brief = citation(&all[1], &me(), Length::Brief).to_plain();
    assert_eq!(
        brief,
        "Sam Student and Ada Example. 2026. Curricula. The Handbook."
    );
}

#[test]
fn test_authors_lists_and_bolding() {
    let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(authors(&names(&["A"]), &[]).to_plain(), "A");
    assert_eq!(authors(&names(&["A", "B"]), &[]).to_plain(), "A and B");
    assert_eq!(
        authors(&names(&["A", "B", "C", "D"]), &[]).to_plain(),
        "A, B, C, and D"
    );
    assert_eq!(authors(&[], &[]).to_plain(), "");
    let rich = authors(&names(&["A", "Me", "B"]), &names(&["Me", "M. E."]));
    assert_eq!(
        rich.0[1],
        crate::rich::Span {
            text: "Me".into(),
            style: Style::Strong,
            url: None
        }
    );
}

#[test]
fn test_link_prefers_the_doi_to_the_url() {
    let url = Some("https://example.org/paper");
    assert_eq!(
        link(Some("10.1/x"), url).as_deref(),
        Some("https://doi.org/10.1/x")
    );
    assert_eq!(link(None, url).as_deref(), url);
    assert_eq!(link(None, None), None);
}

#[test]
fn test_stop_after_punctuation_adds_only_a_space() {
    let ends = |text: &str| {
        let mut rich = Rich::default();
        rich.plain(text);
        stop(&mut rich);
        rich.to_plain()
    };
    assert_eq!(ends("Why?"), "Why? ");
    assert_eq!(ends("Wow!"), "Wow! ");
    assert_eq!(ends("Proc."), "Proc. ");
    assert_eq!(ends("Plain"), "Plain. ");
}

/// A keynote by `speakers` at Example Conf, with its event's place and
/// dates when given.
fn a_talk(speakers: &[&str], place: Option<&str>, dates: Option<&str>) -> Talk {
    Talk {
        kind: "Keynote".into(),
        speakers: speakers.iter().map(|s| (*s).to_owned()).collect(),
        event: "Example Conf".into(),
        location: place.map(str::to_owned),
        event_dates: dates.map(str::to_owned),
        ..crate::testing::talk("t", "On Examples", "2026-03-15")
    }
}

#[test]
fn test_talk_forms() {
    let full = talk(
        &a_talk(&["Ada Example", "Dana Chen"], Some("Springfield"), None),
        &me(),
    );
    assert_eq!(
        full.to_plain(),
        "Keynote: Ada Example and Dana Chen, “On Examples”, Example Conf, Springfield. March 15, 2026"
    );
    let styles: Vec<Style> = full.0.iter().map(|span| span.style).collect();
    assert_eq!(styles[..3], [Style::Strong, Style::Plain, Style::Strong]);
    let bare = talk(&a_talk(&[], None, Some("March 14–16, 2026")), &me());
    assert_eq!(
        bare.to_plain(),
        "Keynote: “On Examples”, Example Conf. March 14–16, 2026"
    );
    let other = talk(&a_talk(&["Dana Chen"], None, None), &me());
    assert!(
        other
            .0
            .iter()
            .skip(1)
            .all(|span| span.style == Style::Plain)
    );
}

#[test]
fn test_citation_journal_missing_parts_leave_no_stray_punctuation() {
    let full = |p: &Publication| citation(p, &me(), Length::Full).to_plain();
    let mut journal = pubs()[2].clone();
    journal.number = None;
    assert_eq!(
        full(&journal),
        "Ada Example. 2018. A Journal Article. Journal of Examples, 12, 1–20."
    );
    journal.venue = None;
    assert_eq!(
        full(&journal),
        "Ada Example. 2018. A Journal Article. 12, 1–20."
    );
    (journal.volume, journal.pages) = (None, None);
    assert_eq!(full(&journal), "Ada Example. 2018. A Journal Article.");
}

#[test]
fn test_citation_chapter_without_book_or_editors() {
    let full = |p: &Publication| citation(p, &me(), Length::Full).to_plain();
    let mut chapter = pubs()[1].clone();
    (chapter.book, chapter.venue) = (None, None);
    assert_eq!(
        full(&chapter),
        "Sam Student and Ada Example. 2026. Curricula. Pat Editor and Kim Editor (Eds.). Example Press, Chapter 9, 92–107."
    );
    chapter.editors = None;
    let text = full(&chapter);
    assert!(!text.contains(". ."), "{text}");
}

#[test]
fn test_citation_without_authors_links_the_url() {
    let mut paper = pubs()[3].clone();
    paper.authors.clear();
    paper.url = Some("https://example.org/q".into());
    let rich = citation(&paper, &me(), Length::Full);
    assert!(
        rich.to_plain().starts_with("2024. Quizzes at Scale."),
        "{}",
        rich.to_plain()
    );
    assert_eq!(
        rich.0.last().unwrap().url.as_deref(),
        Some("https://example.org/q")
    );
}

#[test]
fn test_citation_venue_ending_in_full_stop_gets_one() {
    let mut paper = pubs()[3].clone();
    paper.venue = Some("Proc. Ex. Conf.".into());
    paper.page_count = None;
    let text = citation(&paper, &me(), Length::Full).to_plain();
    assert_eq!(
        text,
        "Ada Example. 2024. Quizzes at Scale. In Proc. Ex. Conf."
    );
}

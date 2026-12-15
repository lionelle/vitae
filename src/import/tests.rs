//! Tests for importing a website's data folder.

use super::*;
use crate::model::Section;
use crate::testing::website;

#[test]
fn test_from_website_reads_every_section_with_ids() {
    let imported = from_website(&website()).unwrap();
    let cv = &imported.cv;
    assert_eq!(cv.profile.name, "Ada Example");
    assert_eq!(cv.profile.education[0].id, "phd-2019");
    assert_eq!(cv.employment[0].id, "associate-teaching-professor-2021");
    assert_eq!(cv.teaching[1].site, Some(false));
    assert_eq!(
        imported.talks_note.as_deref(),
        Some("I also present to faculty committees a few times a year.")
    );
    let roles = cv.views(&Section::Service);
    assert_eq!(roles.len(), 3);
    assert!(roles.iter().all(|r| !r.id.is_empty()));
    assert_eq!(
        imported.private.unwrap().email.as_deref(),
        Some("ada@example.com")
    );
}

#[test]
fn test_from_website_publications_survive_as_bibtex() {
    let imported = from_website(&website()).unwrap();
    let parsed = bib::parse(&imported.bib);
    assert_eq!(parsed.problems, []);
    let keys: Vec<&str> = parsed.publications.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "example2025spacing",
            "student2026curricula",
            "example2024quizzes",
            "example2020tutoring",
            "example2018journal"
        ]
    );
    let chapter = &parsed.publications[1];
    assert_eq!(chapter.kind, PubKind::Chapter);
    assert_eq!(
        chapter.venue.as_deref(),
        Some("Curriculum in Higher Education")
    );
    assert_eq!(
        chapter.book.as_deref(),
        Some("Curriculum in Higher Education: A Handbook")
    );
    assert!(parsed.publications[3].review);
    assert_eq!(parsed.publications[2].kind, PubKind::Abstract);
}

#[test]
fn test_from_website_talks_become_talk_entries() {
    let imported = from_website(&website()).unwrap();
    let parsed = bib::parse(&imported.bib);
    assert_eq!(parsed.problems, []);
    let talks: Vec<(&str, &str, &[String])> = parsed
        .talks
        .iter()
        .map(|t| (t.key.as_str(), t.kind.as_str(), t.speakers.as_slice()))
        .collect();
    assert_eq!(
        talks,
        [
            (
                "example2026spacing",
                "Invited Presentation",
                &["Ada Example".to_owned()][..]
            ),
            ("panelist2024bridge", "Panelist", &[][..]),
        ]
    );
    let panel = &parsed.talks[1];
    assert_eq!(panel.event_dates.as_deref(), Some("November 7-9, 2024"));
    assert_eq!(panel.date, Date::parse("2024-11").unwrap());
    assert!(
        imported
            .bib
            .contains("@unpublished{panelist2024bridge,\n  keywords   = {talk},")
    );
}

#[test]
fn test_from_website_talk_keys_avoid_the_papers() {
    let dir = tempfile::tempdir().unwrap();
    let source = Store::new(dir.path());
    std::fs::write(source.path("profile.yml"), "name: Ada Example\n").unwrap();
    let paper = "- {title: Spacing, authors: [Ada Example], year: 2026, date: 2026-01, type: conference, venue: V}\n";
    std::fs::write(source.path(PUBLICATIONS_YAML), paper).unwrap();
    let talk = "talks:\n- {type: Talk, speakers: 'Example, Ada', title: Spacing, event: E, date: 2026-08}\n";
    std::fs::write(source.path(RETIRED_TALKS), talk).unwrap();
    let parsed = bib::parse(&from_website(dir.path()).unwrap().bib);
    assert_eq!(parsed.publications[0].key, "example2026spacing");
    assert_eq!(parsed.talks[0].key, "example2026spacing-2");
}

#[test]
fn test_from_website_talks_that_would_lose_a_field_fail() {
    let dir = tempfile::tempdir().unwrap();
    let source = Store::new(dir.path());
    std::fs::write(source.path("profile.yml"), "name: Ada Example\n").unwrap();
    let term = "talks:\n- {type: Talk, title: Termly, event: E, date: Fall 2024}\n";
    std::fs::write(source.path(RETIRED_TALKS), term).unwrap();
    let err = from_website(dir.path()).unwrap_err().to_string();
    assert!(
        err.contains("`Termly`: `date`: a term (`Fall 2024`) has no BibTeX form"),
        "{err}"
    );
    let braced =
        "talks:\n- {type: Talk, speakers: '{Barnes and Noble}', title: T, event: E, date: 2024}\n";
    std::fs::write(source.path(RETIRED_TALKS), braced).unwrap();
    let parsed = bib::parse(&from_website(dir.path()).unwrap().bib);
    // Braces are text in YAML, not BibTeX grouping, so the name splits;
    // what matters is that the import does not report it lost.
    assert_eq!(parsed.talks[0].speakers.len(), 2);
    std::fs::write(source.path(RETIRED_TALKS), "talks: [{titel: x}]\n").unwrap();
    let err = from_website(dir.path()).unwrap_err().to_string();
    assert!(err.contains("unknown field `titel`"), "{err}");
}

#[test]
fn test_bibtex_text_is_escaped_and_readable() {
    let imported = from_website(&website()).unwrap();
    for expected in [
        "= {Curricula \\& Complexity: 60 Programs},",
        "= {92--107},",
        "= {Ada Example and Jörg Müller and Lee Coauthor},",
        "@incollection{student2026curricula,\n",
    ] {
        assert!(imported.bib.contains(expected), "missing {expected}");
    }
}

#[test]
fn test_from_website_missing_folder_or_bad_file() {
    let dir = tempfile::tempdir().unwrap();
    assert!(from_website(&dir.path().join("nope")).is_err());
    std::fs::write(dir.path().join("profile.yml"), "name: A\n").unwrap();
    std::fs::write(
        dir.path().join(PUBLICATIONS_YAML),
        "- title: T\n  colour: red\n",
    )
    .unwrap();
    let err = from_website(dir.path()).unwrap_err().to_string();
    assert!(err.contains("publications.yml"), "{err}");
}

#[test]
fn test_from_website_without_publications_or_private() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("profile.yml"), "name: A\n").unwrap();
    let imported = from_website(dir.path()).unwrap();
    assert_eq!(imported.bib, "");
    assert_eq!(imported.private, None);
}

/// A minimal legacy publication of `kind`.
fn legacy(kind: &str) -> LegacyPublication {
    LegacyPublication {
        title: "T".into(),
        authors: vec!["A B".into()],
        year: 2020,
        date: "2020-05".into(),
        kind: kind.into(),
        venue: "V".into(),
        venue_short: None,
        doi: None,
        award: None,
        short: None,
        review: None,
        location: None,
        event_dates: None,
        publisher: None,
        pages: None,
        page_count: None,
        editors: None,
        book: None,
        chapter: None,
        volume: None,
    }
}

#[test]
fn test_entry_type_for_each_kind() {
    let cases = [
        ("conference", "inproceedings", None),
        ("abstract", "inproceedings", Some("abstract")),
        ("workshop", "inproceedings", Some("workshop")),
        ("journal", "article", None),
        ("chapter", "incollection", None),
        ("poster", "misc", Some("poster")),
    ];
    for (kind, entry_type, cvtype) in cases {
        let publication = legacy(kind);
        assert_eq!(publication.entry_type(), (entry_type, cvtype), "{kind}");
    }
}

#[test]
fn test_when_rejects_bad_or_disagreeing_dates() {
    let mut publication = legacy("conference");
    assert_eq!(publication.when().unwrap().to_string(), "2020-05");
    publication.date = "2019-05".into();
    assert!(
        publication
            .when()
            .unwrap_err()
            .contains("disagrees with year 2020")
    );
    publication.date = "2020-5".into();
    assert!(publication.when().unwrap_err().contains("is not a date"));
}

#[test]
fn test_to_bib_reports_bad_dates_and_misplaced_book() {
    let mut bad_date = legacy("conference");
    bad_date.date = "2020-5".into();
    let err = to_bib(&[bad_date], &mut HashSet::new())
        .unwrap_err()
        .to_string();
    assert!(err.contains("`T`: `2020-5` is not a date"), "{err}");
    let mut book = legacy("conference");
    book.book = Some("B".into());
    let err = to_bib(&[book], &mut HashSet::new())
        .unwrap_err()
        .to_string();
    assert!(err.contains("`book` is only for chapters"), "{err}");
}

#[test]
fn test_to_bib_named_month_and_bookless_chapter_survive() {
    let mut named = legacy("conference");
    named.date = "May 2020".into();
    assert!(to_bib(&[named], &mut HashSet::new()).is_ok());
    assert!(to_bib(&[legacy("chapter")], &mut HashSet::new()).is_ok());
}

#[test]
fn test_from_website_takes_a_news_list() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("profile.yml"), "name: A\n").unwrap();
    let news = "# Newest first.\n- title: T\n  url: https://example.org/t/\n  source: S\n  date: 2025-07\n  tag: profile\n- title: U\n  url: https://example.org/u/\n  source: S\n";
    std::fs::write(dir.path().join("news.yml"), news).unwrap();
    let imported = from_website(dir.path()).unwrap();
    let ids: Vec<&str> = imported.cv.news.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["t-2025", "u"]);
}

#[test]
fn test_from_website_takes_a_projects_list() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("profile.yml"), "name: A\n").unwrap();
    let projects = "# highlight: true puts a project on the home page.\n\
        - title: Q Tool\n  description: >-\n    Does a thing,\n    well.\n  url: https://example.org/q/\n\
        \x20 links:\n    - label: 'Install: cargo install q'\n      url: https://example.org/q/install/\n\
        \x20 role: lead\n  status: active\n  highlight: true\n";
    std::fs::write(dir.path().join("projects.yml"), projects).unwrap();
    let imported = from_website(dir.path()).unwrap();
    let project = &imported.cv.projects[0];
    assert_eq!(project.id, "q-tool");
    assert_eq!(project.description.as_deref(), Some("Does a thing, well."));
    assert!(project.highlight && project.links[0].label.starts_with("Install"));
}

#[test]
fn test_from_website_refuses_unclaimed_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("profile.yml"),
        "name: A
",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("awards.yml"),
        "- x
",
    )
    .unwrap();
    let err = from_website(dir.path()).unwrap_err().to_string();
    assert!(err.contains("awards.yml: vitae has no place"), "{err}");
}

#[test]
fn test_verify_reports_lost_fields() {
    let publication = legacy("conference");
    let written =
        "@inproceedings{k, title={Other}, author={A B}, year={2020}, month={5}, booktitle={V}}";
    let err = verify(&publication, publication.when().unwrap(), "k", written)
        .unwrap_err()
        .to_string();
    assert!(err.contains("`k` (T) lost: title"), "{err}");
    let err = verify(
        &publication,
        publication.when().unwrap(),
        "k",
        "@inproceedings{k, title={T}}",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("lost:"), "{err}");
}

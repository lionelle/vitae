//! Tests for importing a website's data folder.

use super::*;
use crate::model::Section;

/// The made-up website data folder in `tests/fixtures`.
fn fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/website")
}

#[test]
fn test_from_website_reads_every_section_with_ids() {
    let imported = from_website(&fixture()).unwrap();
    let cv = &imported.cv;
    assert_eq!(cv.profile.name, "Ada Example");
    assert_eq!(cv.profile.education[0].id, "phd-2019");
    assert_eq!(cv.employment[0].id, "associate-teaching-professor-2021");
    assert_eq!(cv.teaching[1].site, Some(false));
    assert_eq!(cv.presentations.talks.len(), 2);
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
    let imported = from_website(&fixture()).unwrap();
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
fn test_bibtex_text_is_escaped_and_readable() {
    let imported = from_website(&fixture()).unwrap();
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
    let err = to_bib(&[bad_date]).unwrap_err().to_string();
    assert!(err.contains("`T`: `2020-5` is not a date"), "{err}");
    let mut book = legacy("conference");
    book.book = Some("B".into());
    let err = to_bib(&[book]).unwrap_err().to_string();
    assert!(err.contains("`book` is only for chapters"), "{err}");
}

#[test]
fn test_to_bib_named_month_and_bookless_chapter_survive() {
    let mut named = legacy("conference");
    named.date = "May 2020".into();
    assert!(to_bib(&[named]).is_ok());
    assert!(to_bib(&[legacy("chapter")]).is_ok());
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

#[test]
fn test_push_date_forms() {
    let cases = [
        (
            Date::parse("2020-05-04").unwrap(),
            vec![("date", "2020-05-04")],
        ),
        (
            Date::parse("2020-05").unwrap(),
            vec![("year", "2020"), ("month", "5")],
        ),
        (Date::Year(2020), vec![("year", "2020")]),
    ];
    for (date, expected) in cases {
        let mut entry = BibEntry::new("misc", "k");
        push_date(&mut entry, date);
        let fields: Vec<(&str, &str)> = entry
            .fields
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        assert_eq!(fields, expected);
    }
}

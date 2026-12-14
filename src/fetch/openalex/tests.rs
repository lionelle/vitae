//! Tests for OpenAlex: paging, author ids, mapping a work, dates, and errors,
//! against recorded responses.

use super::*;
use crate::fetch::recorded::Recorded;

/// The URL of page `number` of author A5000000001's works.
fn page(number: u64, extra: &str) -> String {
    format!(
        "{WORKS}?filter=authorships.author.id:A5000000001{extra}&select={SELECT}\
         &per-page={PER_PAGE}&page={number}"
    )
}

/// OpenAlex with the two recorded pages of A5000000001's works.
fn recorded() -> Recorded {
    Recorded::default()
        .file(&page(1, ""), 200, "openalex-author-page-1.json")
        .file(&page(2, ""), 200, "openalex-author-page-2.json")
}

/// A query for A5000000001's works.
fn query() -> Query<'static> {
    Query {
        author: "https://openalex.org/A5000000001",
        ..Query::default()
    }
}

#[test]
fn test_works_pages_merges_versions_and_sorts_newest_first() {
    let works = works(&recorded(), &query()).unwrap();
    let titles: Vec<&str> = works.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Testing Things at Scale",
            "Feedback Loops in Large Courses",
            "A Workshop Report on Peer Review",
            "An Old Paper",
            "Pair Programming in Practice",
        ]
    );
    let feedback = &works[1];
    assert_eq!(feedback.doi.as_deref(), Some("10.5555/2023.2002"));
    assert_eq!(feedback.openalex.as_deref(), Some("W4000000003"));
}

#[test]
fn test_works_maps_fields() {
    let works = works(&recorded(), &query()).unwrap();
    let first = &works[0];
    assert_eq!(first.kind, PubKind::Conference);
    assert_eq!(first.authors, ["Ada Example", "Bo Sample"]);
    assert_eq!(first.date, Date::parse("2024-03").ok());
    assert_eq!(first.pages.as_deref(), Some("101–107"));
    let workshop = &works[2];
    assert_eq!(
        (workshop.kind, workshop.date),
        (PubKind::Conference, Some(Date::Year(2021)))
    );
    assert_eq!(
        (workshop.doi.as_deref(), workshop.pages.as_deref()),
        (None, Some("4"))
    );
    assert_eq!(works[3].kind, PubKind::Journal);
    assert_eq!(
        (works[4].kind, works[4].venue.as_deref()),
        (PubKind::Chapter, None)
    );
}

#[test]
fn test_page_url_with_since_email_and_key() {
    let query = Query {
        since: Some(2022),
        email: Some("a+b@example.com"),
        api_key: Some("k/1"),
        ..query()
    };
    let url = page_url(&query, "A5000000001", 1);
    let expected = page(1, ",from_publication_date:2022-01-01");
    assert_eq!(
        url,
        format!("{expected}&mailto=a%2Bb@example.com&api_key=k%2F1")
    );
}

#[test]
fn test_works_reports_bad_ids_status_and_json() {
    for bad in ["W123", "A", "Axyz", ""] {
        let query = Query {
            author: bad,
            ..Query::default()
        };
        let err = works(&Recorded::default(), &query).unwrap_err().to_string();
        assert!(err.contains("is not an OpenAlex author id"), "{err}");
    }
    let missing = works(&Recorded::default(), &query())
        .unwrap_err()
        .to_string();
    assert!(
        missing.starts_with("api.openalex.org failed:\nHTTP 404"),
        "{missing}"
    );
    let http = Recorded::default().file(&page(1, ""), 200, "doi-10.5555-2024.1001.bib");
    let bad = works(&http, &query()).unwrap_err().to_string();
    assert!(bad.contains("page 1 is not the JSON expected"), "{bad}");
}

#[test]
fn test_author_id_forms() {
    assert_eq!(author_id("A123").unwrap(), "A123");
    assert_eq!(author_id(" a123 ").unwrap(), "A123");
    assert_eq!(author_id("https://openalex.org/A123/").unwrap(), "A123");
}

#[test]
fn test_date_trusts_month_not_day() {
    let work = |date: Option<&str>, year: Option<i32>| OpenAlexWork {
        id: "W1".into(),
        doi: None,
        title: Some("T".into()),
        publication_year: year,
        publication_date: date.map(str::to_owned),
        kind: None,
        type_crossref: None,
        primary_location: None,
        authorships: vec![],
        biblio: None,
    };
    assert_eq!(
        work(Some("2020-05-17"), None).date(),
        Date::parse("2020-05").ok()
    );
    assert_eq!(
        work(Some("2020-01-01"), None).date(),
        Some(Date::Year(2020))
    );
    assert_eq!(work(None, Some(2019)).date(), Some(Date::Year(2019)));
    assert_eq!(
        work(Some("garbage"), Some(2018)).date(),
        Some(Date::Year(2018))
    );
    assert_eq!(work(None, None).date(), None);
}

#[test]
fn test_title_key_ignores_case_braces_and_punctuation() {
    let cases = [
        (
            "Feedback {Loops}, in Large Courses.",
            "feedback loops in large courses",
        ),
        ("Café Études", "cafe etudes"),
        ("", ""),
    ];
    for (title, key) in cases {
        assert_eq!(title_key(title), key, "{title}");
    }
}

/// A preprint and the published version of one paper.
fn versions() -> (Work, Work) {
    let mut preprint = Work::new(PubKind::Other, "x");
    preprint.venue = Some("ExampleRxiv".into());
    let mut published = Work::new(PubKind::Journal, "X.");
    published.doi = Some("10.1/x".into());
    published.venue = Some("J".into());
    (preprint, published)
}

#[test]
fn test_rank_prefers_doi_then_venue() {
    let (preprint, published) = versions();
    assert!(rank(&published) > rank(&preprint));
    assert_eq!(rank(&Work::new(PubKind::Other, "y")), (false, false));
}

#[test]
fn test_merge_versions_keeps_the_best_in_either_order() {
    let (preprint, published) = versions();
    let merged = merge_versions(vec![preprint.clone(), published.clone()]);
    assert_eq!(merged, std::slice::from_ref(&published));
    let merged = merge_versions(vec![published.clone(), preprint]);
    assert_eq!(merged, [published]);
}

#[test]
fn test_works_stops_at_an_empty_page() {
    let http = Recorded::default()
        .file(&page(1, ""), 200, "openalex-author-page-2.json")
        .text(
            &page(2, ""),
            200,
            r#"{"meta": {"count": 999}, "results": []}"#,
        );
    let works = works(&http, &query()).unwrap();
    assert_eq!(works.len(), 3);
    assert_eq!(http.asked.borrow().len(), 2);
}

#[test]
fn test_works_refuses_more_than_it_pages_through() {
    let one = r#"{"meta": {"count": 99999}, "results": [{"id": "W1", "title": "T"}]}"#;
    let http = (1..=MAX_PAGES).fold(Recorded::default(), |http, n| {
        http.text(&page(n, ""), 200, one)
    });
    let err = works(&http, &query()).unwrap_err().to_string();
    assert_eq!(
        err,
        "A5000000001 has more than 10000 works on OpenAlex; narrow them with --since"
    );
    let no_count = Recorded::default().text(&page(1, ""), 200, r#"{"meta": {}, "results": []}"#);
    assert!(works(&no_count, &query()).is_err());
}

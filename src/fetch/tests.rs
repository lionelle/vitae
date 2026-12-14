//! Tests for fetching a DOI's BibTeX (doi.org, then Crossref) and the HTTP
//! helpers' messages, against recorded responses.

use super::recorded::Recorded;
use super::*;

/// The doi.org URL of the recorded conference paper.
const DOI_ORG: &str = "https://doi.org/10.5555/2024.1001";

#[test]
fn test_doi_bibtex_prefers_doi_org() {
    let http = Recorded::default().file(DOI_ORG, 200, "doi-10.5555-2024.1001.bib");
    let bibtex = doi_bibtex(&http, "https://doi.org/10.5555/2024.1001").unwrap();
    assert!(bibtex.contains("@inproceedings{Example_2024"), "{bibtex}");
    assert_eq!(*http.asked.borrow(), [DOI_ORG]);
}

#[test]
fn test_doi_bibtex_falls_back_to_crossref() {
    let crossref = "https://api.crossref.org/works/10.5555/2023.2002";
    let http = Recorded::default()
        .status("https://doi.org/10.5555/2023.2002", 406)
        .file(crossref, 200, "crossref-10.5555-2023.2002.json");
    let bibtex = doi_bibtex(&http, "doi:10.5555/2023.2002").unwrap();
    let parsed = bib::parse(&bibtex);
    assert_eq!(parsed.problems, []);
    let paper = &parsed.publications[0];
    assert_eq!(paper.title, "Feedback Loops in Large Courses");
    assert_eq!(
        paper.authors,
        ["Bo Sample", "Ada J. Example", "Example Lab"]
    );
    assert_eq!(paper.kind, PubKind::Journal);
    assert_eq!(paper.doi.as_deref(), Some("10.5555/2023.2002"));
}

#[test]
fn test_doi_bibtex_ignores_a_doi_org_page_that_is_not_bibtex() {
    let http = Recorded::default().file(DOI_ORG, 200, "crossref-10.5555-2023.2002.json");
    let err = doi_bibtex(&http, "10.5555/2024.1001").unwrap_err();
    assert!(matches!(err, Error::External { .. }), "{err}");
}

#[test]
fn test_encode_doi_and_host() {
    assert_eq!(encode_doi("10.1000/a(b);c:d"), "10.1000/a(b);c:d");
    assert_eq!(
        encode_doi("10.1000/x y#z<é>"),
        "10.1000/x%20y%23z%3C%C3%A9%3E"
    );
    assert_eq!(
        host("https://api.crossref.org/works/x?y"),
        "api.crossref.org"
    );
    assert_eq!(host("doi.org"), "doi.org");
}

#[test]
fn test_get_ok_names_host_and_status() {
    let err = get_ok(&Recorded::default(), "https://doi.org/x", JSON).unwrap_err();
    assert_eq!(
        err.to_string(),
        "doi.org failed:\nHTTP 404 for https://doi.org/x"
    );
}

#[test]
fn test_get_ok_leaves_query_out_of_messages() {
    let url = "https://api.openalex.org/works?api_key=secret&mailto=me@example.com";
    let err = get_ok(&Recorded::default(), url, JSON)
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "api.openalex.org failed:\nHTTP 404 for https://api.openalex.org/works"
    );
    let echoed = failed(url, format_args!("could not reach {url}")).to_string();
    assert!(
        !echoed.contains("secret") && !echoed.contains("me@"),
        "{echoed}"
    );
}

#[test]
fn test_response_is_ok_range() {
    let response = |status| Response {
        status,
        body: String::new(),
    };
    assert!(response(200).is_ok() && response(204).is_ok());
    assert!(!response(199).is_ok() && !response(301).is_ok() && !response(500).is_ok());
}

#[test]
fn test_clean_title() {
    let cases = [
        ("A <i>Title</i>.", "A Title"),
        ("  Spaced\n  out  ", "Spaced out"),
        ("Ends with dots...", "Ends with dots"),
        ("x > y", "x > y"),
        ("Sorting n < 1000 Items", "Sorting n < 1000 Items"),
        ("a <b>bold</b> and x<y", "a bold and x<y"),
        ("open <tag never closed", "open <tag never closed"),
    ];
    for (raw, clean) in cases {
        assert_eq!(clean_title(raw), clean, "{raw}");
    }
}

#[test]
fn test_work_to_entry_per_kind() {
    let mut work = Work::new(PubKind::Abstract, "On Things");
    work.authors = vec!["Example, Ada".into()];
    work.venue = Some("Conf".into());
    work.date = Some(Date::Year(2020));
    work.openalex = Some("W1".into());
    let text = work.to_entry("k").to_bibtex();
    assert!(text.starts_with("@inproceedings{k,"), "{text}");
    for field in [
        "booktitle = {Conf}",
        "openalex  = {W1}",
        "cvtype    = {abstract}",
    ] {
        assert!(text.contains(field), "{field} in {text}");
    }
    work.kind = PubKind::Other;
    assert!(
        work.to_entry("k")
            .to_bibtex()
            .contains("howpublished = {Conf}")
    );
    work.kind = PubKind::Journal;
    let parsed = bib::parse(&work.to_entry("k").to_bibtex());
    assert_eq!(parsed.publications[0].venue.as_deref(), Some("Conf"));
}

#[test]
fn test_doi_bibtex_reports_an_unreachable_network() {
    let http = Recorded::default().unreachable(DOI_ORG);
    let err = doi_bibtex(&http, "10.5555/2024.1001")
        .unwrap_err()
        .to_string();
    assert_eq!(err, "doi.org failed:\nconnection refused");
}

#[test]
fn test_clean_title_drops_terminal_escapes() {
    assert_eq!(clean_title("Red\u{1b}[31m Title\u{7}\n"), "Red[31m Title");
}

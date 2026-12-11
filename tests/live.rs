//! The one test that talks to the real doi.org, Crossref and OpenAlex, to
//! catch a change in their formats that the recorded responses in
//! `tests/fixtures/http/` would hide. Ignored by default, and never run in
//! CI (which runs only `tests/latex.rs` with `--ignored`):
//!
//! ```text
//! memcap cargo test --all-features --test live -- --ignored
//! ```

use vitae::fetch::openalex::{self, Query};
use vitae::fetch::{Web, crossref, doi_bibtex};
use vitae::model::bib::{self, PubKind};

/// A well-known paper: Dijkstra, "Go To Statement Considered Harmful".
const DOI: &str = "10.1145/362929.362947";

/// Its author's OpenAlex id.
const AUTHOR: &str = "A5103596518";

#[test]
#[ignore = "talks to doi.org, Crossref and OpenAlex"]
fn test_live_services_answer_in_the_formats_vitae_reads() {
    let web = Web::default();
    let bibtex = doi_bibtex(&web, DOI).unwrap();
    let taken = std::collections::HashSet::<String>::new();
    let fields = vitae::edit::fields::Fields::new();
    let (text, _) = vitae::edit::papers::add_bibtex("", &bibtex, &fields, &taken).unwrap();
    let parsed = bib::parse(&text);
    assert_eq!(parsed.problems, [], "{text}");
    assert!(
        parsed.publications[0].title.contains("go to statement"),
        "{text}"
    );
    let work = crossref::work(&web, DOI).unwrap();
    assert_eq!(work.kind, PubKind::Journal);
    let query = Query {
        author: AUTHOR,
        since: Some(1975),
        ..Query::default()
    };
    let works = openalex::works(&web, &query).unwrap();
    assert_ne!(works, []);
    assert!(
        works
            .iter()
            .all(|w| w.date.is_some_and(|d| d.year() >= 1975))
    );
}

//! Crossref's metadata for a DOI (`api.crossref.org/works/<doi>`), used
//! when doi.org has no BibTeX for it.

use serde::Deserialize;

use super::{Http, JSON, Work, encode_doi, failed, get_ok};
use crate::date::Date;
use crate::error::Result;
use crate::model::bib::PubKind;

/// The works endpoint.
const WORKS: &str = "https://api.crossref.org/works/";

/// The envelope Crossref wraps a work in.
#[derive(Debug, Deserialize)]
struct Envelope {
    /// The work.
    message: Message,
}

/// The parts of a Crossref work vitae uses.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Message {
    /// The DOI.
    #[serde(rename = "DOI")]
    doi: String,
    /// `journal-article`, `proceedings-article`, `book-chapter`, ….
    #[serde(rename = "type", default)]
    kind: String,
    /// The title (a list, usually of one).
    #[serde(default)]
    title: Vec<String>,
    /// The authors.
    #[serde(default)]
    author: Vec<Person>,
    /// The journal, proceedings or book.
    #[serde(default)]
    container_title: Vec<String>,
    /// When it was published (print or online, whichever came first).
    published: Option<Parts>,
    /// When it was issued, for works without `published`.
    issued: Option<Parts>,
    /// The volume.
    volume: Option<String>,
    /// The issue.
    issue: Option<String>,
    /// The pages (`147-148`).
    page: Option<String>,
    /// The publisher.
    publisher: Option<String>,
}

/// A Crossref author: a person's given and family names, or an
/// organisation's name.
#[derive(Debug, Deserialize)]
struct Person {
    /// Given names.
    given: Option<String>,
    /// Family name.
    family: Option<String>,
    /// An organisation's name.
    name: Option<String>,
}

/// A Crossref date: `[[year, month, day]]`, with month and day optional.
#[derive(Debug, Deserialize)]
struct Parts {
    /// The date's parts.
    #[serde(rename = "date-parts", default)]
    date_parts: Vec<Vec<Option<i32>>>,
}

impl Parts {
    /// The date these parts give, if they give a year.
    fn date(&self) -> Option<Date> {
        let parts = self.date_parts.first()?;
        let mut numbers = parts.iter().map_while(|p| *p);
        let year = numbers.next()?;
        let text = match (numbers.next(), numbers.next()) {
            (Some(month), Some(day)) => format!("{year}-{month:02}-{day:02}"),
            (Some(month), None) => format!("{year}-{month:02}"),
            _ => year.to_string(),
        };
        Date::parse(&text).ok()
    }
}

impl Person {
    /// The name as BibTeX writes it: `Family, Given`.
    fn bibtex_name(&self) -> Option<String> {
        match (&self.family, &self.given, &self.name) {
            (Some(family), Some(given), _) => Some(format!("{family}, {given}")),
            (Some(one), None, _) | (None, _, Some(one)) => Some(one.clone()),
            (None, _, None) => None,
        }
    }
}

/// What Crossref knows about `doi`.
///
/// # Errors
///
/// [`Error::External`](crate::error::Error::External) when Crossref has no
/// such DOI, the network fails, or the response is not the JSON expected.
pub fn work(http: &dyn Http, doi: &str) -> Result<Work> {
    let url = format!("{WORKS}{}", encode_doi(doi));
    let body = get_ok(http, &url, JSON)?;
    let envelope: Envelope = serde_json::from_str(&body)
        .map_err(|err| failed(&url, format_args!("unexpected response for {doi}: {err}")))?;
    Ok(envelope.message.into_work())
}

impl Message {
    /// The work this message describes.
    fn into_work(self) -> Work {
        let kind = match self.kind.as_str() {
            "journal-article" => PubKind::Journal,
            "proceedings-article" => PubKind::Conference,
            "book-chapter" | "book-section" | "book-part" => PubKind::Chapter,
            _ => PubKind::Other,
        };
        let title = self.title.first().map_or("", String::as_str);
        let date = self.published.or(self.issued).and_then(|p| p.date());
        Work {
            authors: self.author.iter().filter_map(Person::bibtex_name).collect(),
            venue: self.container_title.into_iter().next(),
            date,
            volume: self.volume,
            number: self.issue,
            pages: self.page.map(|p| p.replace('-', "–")),
            publisher: self.publisher,
            doi: Some(self.doi),
            ..Work::new(kind, title)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::recorded::Recorded;

    #[test]
    fn test_work_reads_a_journal_article() {
        let url = "https://api.crossref.org/works/10.5555/2023.2002";
        let http = Recorded::default().file(url, 200, "crossref-10.5555-2023.2002.json");
        let work = work(&http, "10.5555/2023.2002").unwrap();
        assert_eq!(work.kind, PubKind::Journal);
        assert_eq!(work.title, "Feedback Loops in Large Courses");
        assert_eq!(
            work.authors,
            ["Sample, Bo", "Example, Ada J.", "Example Lab"]
        );
        assert_eq!(work.venue.as_deref(), Some("Journal of Example Studies"));
        assert_eq!(work.date, Some(Date::parse("2023-09-14").unwrap()));
        assert_eq!(work.pages.as_deref(), Some("33–51"));
        assert_eq!(
            (work.volume.as_deref(), work.number.as_deref()),
            (Some("7"), Some("2"))
        );
    }

    #[test]
    fn test_work_errors_on_missing_doi_and_bad_json() {
        let missing = work(&Recorded::default(), "10.5555/none").unwrap_err();
        assert!(
            missing
                .to_string()
                .starts_with("api.crossref.org failed:\nHTTP 404")
        );
        let url = "https://api.crossref.org/works/10.5555/bad";
        let http = Recorded::default().file(url, 200, "openalex-author-page-2.json");
        let bad = work(&http, "10.5555/bad").unwrap_err().to_string();
        assert!(bad.contains("unexpected response for 10.5555/bad"), "{bad}");
    }

    #[test]
    fn test_parts_date_forms() {
        let date = |parts: Vec<Option<i32>>| {
            Parts {
                date_parts: vec![parts],
            }
            .date()
        };
        assert_eq!(date(vec![Some(2020)]), Some(Date::Year(2020)));
        assert_eq!(date(vec![Some(2020), Some(3)]), Date::parse("2020-03").ok());
        assert_eq!(
            date(vec![Some(2020), None, Some(4)]),
            Some(Date::Year(2020))
        );
        assert_eq!(date(vec![None]), None);
        assert_eq!(Parts { date_parts: vec![] }.date(), None);
    }

    #[test]
    fn test_bibtex_name_forms() {
        let person = |json: &str| serde_json::from_str::<Person>(json).unwrap().bibtex_name();
        assert_eq!(
            person(r#"{"family": "Doe", "given": "Jo"}"#).as_deref(),
            Some("Doe, Jo")
        );
        assert_eq!(person(r#"{"family": "Plato"}"#).as_deref(), Some("Plato"));
        assert_eq!(
            person(r#"{"name": "Example Lab"}"#).as_deref(),
            Some("Example Lab")
        );
        assert_eq!(person("{}"), None);
    }

    #[test]
    fn test_into_work_kind_by_crossref_type() {
        let kind = |kind: &str| {
            let json = format!(r#"{{"DOI": "x", "type": "{kind}"}}"#);
            serde_json::from_str::<Message>(&json)
                .unwrap()
                .into_work()
                .kind
        };
        assert_eq!(kind("proceedings-article"), PubKind::Conference);
        assert_eq!(kind("book-chapter"), PubKind::Chapter);
        assert_eq!(kind("posted-content"), PubKind::Other);
    }
}

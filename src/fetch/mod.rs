//! The web services vitae reads: doi.org for a DOI's BibTeX (by content
//! negotiation), Crossref for its metadata when doi.org has no BibTeX, and
//! OpenAlex for an author's works. Every request goes through [`Http`], so
//! tests replay recorded responses instead of touching the network.

pub mod crossref;
pub mod openalex;

use std::fmt::{self, Write as _};
use std::time::Duration;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::model::bib::entry::NEW_KEY;
use crate::model::bib::{self, BibEntry, PubKind, field};

/// The `Accept` header that asks doi.org for BibTeX.
const BIBTEX: &str = "application/x-bibtex";

/// The `Accept` header for JSON APIs.
const JSON: &str = "application/json";

/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// A response to a GET.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// The HTTP status.
    pub status: u16,
    /// The body, as text.
    pub body: String,
}

impl Response {
    /// Whether the status is a success (2xx).
    #[must_use]
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Makes GET requests.
pub trait Http {
    /// GETs `url` with `accept` as the `Accept` header, following
    /// redirects.
    ///
    /// # Errors
    ///
    /// [`Error::External`] when no response arrives (no network, a timeout,
    /// a TLS failure). An error status is a response, not an error.
    fn get(&self, url: &str, accept: &str) -> Result<Response>;
}

/// The network, through `ureq`: `User-Agent: vitae/<version>`, a time limit
/// per request, redirects followed.
#[derive(Clone, Debug)]
pub struct Web {
    /// The HTTP client.
    agent: ureq::Agent,
}

impl Default for Web {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            // A redirect to plain http would let anyone on the way rewrite
            // the BibTeX that goes into the .bib.
            .https_only(true)
            .http_status_as_error(false)
            .user_agent(concat!("vitae/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl Http for Web {
    fn get(&self, url: &str, accept: &str) -> Result<Response> {
        let request = self.agent.get(url).header("Accept", accept);
        let mut response = request.call().map_err(|err| failed(url, err))?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string();
        let body = body.map_err(|err| failed(url, err))?;
        Ok(Response { status, body })
    }
}

/// [`Error::External`] for a request to `url` that failed with `err`.
fn failed(url: &str, err: impl fmt::Display) -> Error {
    let message = err.to_string().replace(url, without_query(url));
    Error::external(host(url), message)
}

/// `url` without its query, which can hold an API key or an email address
/// that must not reach messages or logs.
fn without_query(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

/// The host part of `url` (`doi.org`), for messages.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?']).next().unwrap_or(rest)
}

/// GETs `url` expecting a success.
///
/// # Errors
///
/// [`Error::External`] naming the host and status when the response is not
/// a success, and as [`Http::get`].
fn get_ok(http: &dyn Http, url: &str, accept: &str) -> Result<String> {
    let response = http.get(url, accept)?;
    if response.is_ok() {
        return Ok(response.body);
    }
    let shown = without_query(url);
    Err(failed(
        url,
        format_args!("HTTP {} for {shown}", response.status),
    ))
}

/// `doi` made safe for a URL path: characters other than letters, digits
/// and `-._~/:;()` are percent-encoded.
#[must_use]
pub fn encode_doi(doi: &str) -> String {
    percent_encode(doi, b"-._~/:;()")
}

/// `text` with every byte except ASCII letters, digits and `keep`
/// percent-encoded.
pub(crate) fn percent_encode(text: &str, keep: &[u8]) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || keep.contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The BibTeX for `doi`: doi.org's when it has some, else an entry built
/// from Crossref's metadata.
///
/// # Errors
///
/// [`Error::External`] when neither service has the DOI or the network
/// fails.
pub fn doi_bibtex(http: &dyn Http, doi: &str) -> Result<String> {
    let doi = bib::bare_doi(doi);
    let url = format!("{}{}", bib::DOI_URL, encode_doi(&doi));
    let response = http.get(&url, BIBTEX)?;
    if response.is_ok() && response.body.trim_start().starts_with('@') {
        return Ok(response.body);
    }
    let work = crossref::work(http, &doi)?;
    Ok(work.to_entry(NEW_KEY).to_bibtex())
}

/// What a service says about a work: enough to write its `.bib` entry.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Work {
    /// What kind of publication.
    pub kind: PubKind,
    /// The title.
    pub title: String,
    /// The authors as BibTeX reads them (`Family, Given` or `Given Family`).
    pub authors: Vec<String>,
    /// The journal, proceedings or book.
    pub venue: Option<String>,
    /// When it was published.
    pub date: Option<Date>,
    /// The volume.
    pub volume: Option<String>,
    /// The issue number.
    pub number: Option<String>,
    /// The page range.
    pub pages: Option<String>,
    /// The publisher.
    pub publisher: Option<String>,
    /// The DOI, bare.
    pub doi: Option<String>,
    /// The OpenAlex work id (`W…`).
    pub openalex: Option<String>,
}

impl Work {
    /// A work of `kind` titled `title`, with nothing else known yet.
    #[must_use]
    pub fn new(kind: PubKind, title: &str) -> Self {
        Self {
            kind,
            title: clean_title(title),
            authors: Vec::new(),
            venue: None,
            date: None,
            volume: None,
            number: None,
            pages: None,
            publisher: None,
            doi: None,
            openalex: None,
        }
    }

    /// The work's `.bib` entry, with citation key `key`.
    #[must_use]
    pub fn to_entry(&self, key: &str) -> BibEntry {
        let (entry_type, cvtype) = self.kind.entry_type();
        let mut entry = BibEntry::new(entry_type, key);
        entry.push("title", self.title.as_str());
        entry.push("author", self.authors.join(" and "));
        entry.push_opt(self.kind.venue_field(), self.venue.as_deref());
        if let Some(date) = self.date {
            entry.push_date(date);
        }
        for (name, value) in [
            ("volume", &self.volume),
            ("number", &self.number),
            ("pages", &self.pages),
            ("publisher", &self.publisher),
            (field::DOI, &self.doi),
            (field::OPENALEX, &self.openalex),
        ] {
            entry.push_opt(name, value.as_deref());
        }
        entry.push_opt(field::CVTYPE, cvtype);
        entry
    }
}

/// A title as a CV shows it: markup tags (`<i>`, `</sub>`) removed,
/// whitespace collapsed, and no trailing full stop. A `<` that starts no
/// tag (`n < 1000`) stays.
#[must_use]
pub fn clean_title(title: &str) -> String {
    let mut text = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(at) = rest.find('<') {
        let (before, from) = rest.split_at(at);
        text.push_str(before);
        let after = from.get(1..).unwrap_or_default();
        let opens_tag = after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
        if let Some(end) = after.find('>').filter(|_| opens_tag) {
            rest = after.get(end + 1..).unwrap_or_default();
        } else {
            text.push('<');
            rest = after;
        }
    }
    text.push_str(rest);
    // Control characters other than spaces (a terminal's ESC) go.
    text.retain(|c| c.is_whitespace() || !c.is_control());
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").trim_end_matches('.').to_owned()
}

/// A recorded response, keyed by URL, for tests.
#[cfg(test)]
pub(crate) mod recorded {
    use std::cell::RefCell;

    use super::{Http, Response, Result};

    /// Replays recorded responses; a URL it does not know gets a 404.
    #[derive(Debug, Default)]
    pub(crate) struct Recorded {
        /// The responses, by URL.
        responses: Vec<(String, Response)>,
        /// Every URL asked for, in order.
        pub(crate) asked: RefCell<Vec<String>>,
        /// URLs whose requests fail with no response.
        unreachable: Vec<String>,
    }

    impl Recorded {
        /// Adds a response with `status` and the text of the fixture
        /// `tests/fixtures/http/<file>` for `url`.
        pub(crate) fn file(self, url: &str, status: u16, file: &str) -> Self {
            let path = crate::testing::project(&format!("tests/fixtures/http/{file}"));
            self.text(url, status, &std::fs::read_to_string(path).unwrap())
        }

        /// Adds a response with `status` and `body` for `url`.
        pub(crate) fn text(mut self, url: &str, status: u16, body: &str) -> Self {
            let body = body.to_owned();
            self.responses
                .push((url.to_owned(), Response { status, body }));
            self
        }

        /// The made-up author A5000000001: both pages of works on OpenAlex,
        /// doi.org's BibTeX for 10.5555/2024.1001, and Crossref's record of
        /// 10.5555/2023.2002 (doi.org has none).
        pub(crate) fn example_author() -> Self {
            let query = super::openalex::Query {
                author: "A5000000001",
                ..super::openalex::Query::default()
            };
            let page = |number| super::openalex::page_url(&query, "A5000000001", number);
            Self::default()
                .file(&page(1), 200, "openalex-author-page-1.json")
                .file(&page(2), 200, "openalex-author-page-2.json")
                .file(
                    "https://doi.org/10.5555/2024.1001",
                    200,
                    "doi-10.5555-2024.1001.bib",
                )
                .file(
                    "https://api.crossref.org/works/10.5555/2023.2002",
                    200,
                    "crossref-10.5555-2023.2002.json",
                )
        }

        /// Makes requests for `url` fail as if the network were down.
        pub(crate) fn unreachable(mut self, url: &str) -> Self {
            self.unreachable.push(url.to_owned());
            self
        }

        /// Adds a response with `status` and an empty body for `url`.
        pub(crate) fn status(self, url: &str, status: u16) -> Self {
            self.text(url, status, "")
        }
    }

    impl Http for Recorded {
        fn get(&self, url: &str, _: &str) -> Result<Response> {
            self.asked.borrow_mut().push(url.to_owned());
            if self.unreachable.iter().any(|u| u == url) {
                return Err(super::failed(url, "connection refused"));
            }
            let found = self.responses.iter().find(|(u, _)| u == url);
            let not_found = Response {
                status: 404,
                body: String::new(),
            };
            Ok(found.map_or(not_found, |(_, r)| r.clone()))
        }
    }
}

#[cfg(test)]
mod tests;

//! OpenAlex: an author's works, read a page (200 works) at a time.

use std::fmt::Write as _;

use serde::Deserialize;

use super::{Http, JSON, Work, failed, get_ok, percent_encode};
use crate::date::Date;
use crate::error::{Error, Result};
use crate::id;
use crate::model::bib::{self, PubKind};

/// The works endpoint.
const WORKS: &str = "https://api.openalex.org/works";

/// The fields asked for, to keep responses small.
const SELECT: &str = "id,doi,title,publication_year,publication_date,type,type_crossref,\
                      primary_location,authorships,biblio";

/// Works per page (OpenAlex's maximum).
const PER_PAGE: u32 = 200;

/// At most this many pages are read: OpenAlex serves numbered pages (which,
/// unlike cursors, need no API key) up to its first 10,000 results.
const MAX_PAGES: u64 = 50;

/// Which works to ask OpenAlex for, and how to ask.
#[derive(Clone, Copy, Debug, Default)]
pub struct Query<'a> {
    /// The author's OpenAlex id (`A5…`, or its URL).
    pub author: &'a str,
    /// Only works published in this year or later.
    pub since: Option<i32>,
    /// A contact email, for OpenAlex's polite pool.
    pub email: Option<&'a str>,
    /// An API key, for a daily budget of one's own.
    pub api_key: Option<&'a str>,
}

/// A page of works.
#[derive(Debug, Deserialize)]
struct Page {
    /// Paging details.
    meta: Meta,
    /// The works on this page.
    #[serde(default)]
    results: Vec<OpenAlexWork>,
}

/// Paging details.
#[derive(Debug, Deserialize)]
struct Meta {
    /// How many works match, over every page.
    count: u64,
}

/// The parts of an OpenAlex work vitae uses.
#[derive(Debug, Deserialize)]
struct OpenAlexWork {
    /// The work's URL (`https://openalex.org/W…`).
    id: String,
    /// The DOI, as a URL.
    doi: Option<String>,
    /// The title.
    title: Option<String>,
    /// The year it was published.
    publication_year: Option<i32>,
    /// The date it was published (`2024-03-01`; unknown parts are `01`).
    publication_date: Option<String>,
    /// OpenAlex's type (`article`, `book-chapter`, `preprint`, …).
    #[serde(rename = "type")]
    kind: Option<String>,
    /// Crossref's type, when there is one.
    type_crossref: Option<String>,
    /// Where it was published.
    primary_location: Option<Location>,
    /// The authors, in order.
    #[serde(default)]
    authorships: Vec<Authorship>,
    /// Volume, issue and pages.
    biblio: Option<Biblio>,
}

/// Where a work was published.
#[derive(Debug, Default, Deserialize)]
struct Location {
    /// The journal, proceedings or repository.
    source: Option<Source>,
}

/// A journal, conference or repository.
#[derive(Debug, Default, Deserialize)]
struct Source {
    /// Its name.
    display_name: Option<String>,
    /// `journal`, `conference`, `repository`, `book series`, ….
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// One author of a work.
#[derive(Debug, Deserialize)]
struct Authorship {
    /// The author.
    author: Author,
}

/// An author.
#[derive(Debug, Deserialize)]
struct Author {
    /// The name, `Given Family`.
    display_name: Option<String>,
}

/// Volume, issue and pages.
#[derive(Debug, Default, Deserialize)]
struct Biblio {
    /// The volume.
    volume: Option<String>,
    /// The issue.
    issue: Option<String>,
    /// The first page.
    first_page: Option<String>,
    /// The last page.
    last_page: Option<String>,
}

/// The bare id (`A5…`) of an OpenAlex author id or URL.
///
/// # Errors
///
/// [`Error::Usage`] when it is not an author id.
pub fn author_id(text: &str) -> Result<String> {
    let last = text
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let digits = last.strip_prefix(['A', 'a']).unwrap_or_default();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Usage(format!(
            "`{text}` is not an OpenAlex author id (A followed by digits)"
        )));
    }
    Ok(format!("A{digits}"))
}

/// The bare id (`W…`) of an OpenAlex work id or URL, as written otherwise.
#[must_use]
pub fn work_id(text: &str) -> String {
    let last = text
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    match last.strip_prefix('w') {
        Some(digits) => format!("W{digits}"),
        None => last.to_owned(),
    }
}

/// Every work OpenAlex lists for the author, with the preprint and published
/// versions of one paper merged, newest first.
///
/// # Errors
///
/// [`Error::Usage`] for a bad author id or more works than OpenAlex pages
/// through, and [`Error::External`] when OpenAlex fails or answers with
/// something unexpected.
pub fn works(http: &dyn Http, query: &Query<'_>) -> Result<Vec<Work>> {
    let author = author_id(query.author)?;
    let mut works = Vec::new();
    let mut seen = 0;
    for number in 1..=MAX_PAGES {
        let page = read_page(http, &page_url(query, &author, number), number)?;
        seen += page.results.len() as u64;
        let done = page.results.is_empty() || seen >= page.meta.count;
        works.extend(page.results.into_iter().filter_map(OpenAlexWork::into_work));
        if done {
            let mut merged = merge_versions(works);
            merged.sort_by_key(|w| std::cmp::Reverse(w.date.map(Date::sort_key)));
            return Ok(merged);
        }
    }
    let most = MAX_PAGES * u64::from(PER_PAGE);
    Err(Error::Usage(format!(
        "{author} has more than {most} works on OpenAlex; narrow them with --since"
    )))
}

/// Page `number` of works, read from `url`.
fn read_page(http: &dyn Http, url: &str, number: u64) -> Result<Page> {
    let body = get_ok(http, url, JSON)?;
    serde_json::from_str(&body).map_err(|err| {
        failed(
            url,
            format_args!("page {number} is not the JSON expected: {err}"),
        )
    })
}

/// The URL of page `number` (from 1) of `author`'s works.
pub(super) fn page_url(query: &Query<'_>, author: &str, number: u64) -> String {
    let mut filter = format!("authorships.author.id:{author}");
    if let Some(year) = query.since {
        let _ = write!(filter, ",from_publication_date:{year}-01-01");
    }
    let mut url =
        format!("{WORKS}?filter={filter}&select={SELECT}&per-page={PER_PAGE}&page={number}");
    for (name, value) in [("mailto", query.email), ("api_key", query.api_key)] {
        if let Some(value) = value {
            let _ = write!(url, "&{name}={}", percent_encode(value, b"-._~@"));
        }
    }
    url
}

impl OpenAlexWork {
    /// The work, or `None` when it has no title.
    fn into_work(self) -> Option<Work> {
        let kind = self.kind();
        let title = self.title.as_deref().filter(|t| !t.trim().is_empty())?;
        let date = self.date();
        let source = self
            .primary_location
            .and_then(|l| l.source)
            .unwrap_or_default();
        let biblio = self.biblio.unwrap_or_default();
        let pages = match (biblio.first_page, biblio.last_page) {
            (Some(first), Some(last)) if first != last => Some(format!("{first}–{last}")),
            (first, last) => first.or(last),
        };
        let names = self
            .authorships
            .into_iter()
            .filter_map(|a| a.author.display_name);
        Some(Work {
            authors: names.collect(),
            venue: source
                .display_name
                .filter(|_| source.kind.as_deref() != Some("repository")),
            date,
            volume: biblio.volume,
            number: biblio.issue,
            pages,
            doi: self.doi.as_deref().map(bib::bare_doi),
            openalex: self.id.rsplit('/').next().map(str::to_owned),
            ..Work::new(kind, title)
        })
    }

    /// The kind of publication, from Crossref's type when there is one,
    /// else from where it was published.
    fn kind(&self) -> PubKind {
        let source = self
            .primary_location
            .as_ref()
            .and_then(|l| l.source.as_ref());
        let source = source.and_then(|s| s.kind.as_deref());
        let crossref = self.type_crossref.as_deref();
        match (crossref, self.kind.as_deref(), source) {
            (Some("proceedings-article"), _, _) | (None, _, Some("conference")) => {
                PubKind::Conference
            }
            (Some("book-chapter"), _, _) | (None, Some("book-chapter"), _) => PubKind::Chapter,
            (Some("journal-article"), _, _) | (None, Some("article"), Some("journal")) => {
                PubKind::Journal
            }
            _ => PubKind::Other,
        }
    }

    /// When it was published, to the month. OpenAlex writes unknown parts
    /// as `01`, so a day is never trusted, and `-01-01` means just the year.
    fn date(&self) -> Option<Date> {
        let year = self.publication_year;
        let Some(date) = self.publication_date.as_deref() else {
            return year.map(Date::Year);
        };
        let month = date.get(5..7).filter(|_| !date.ends_with("-01-01"));
        let text = match month {
            Some(month) => format!("{}-{month}", date.get(..4).unwrap_or_default()),
            None => date.get(..4).unwrap_or_default().to_owned(),
        };
        Date::parse(&text).ok().or(year.map(Date::Year))
    }
}

/// `works` with the versions of one paper (same title) merged into the best
/// one: published with a DOI over a preprint, the first otherwise.
fn merge_versions(works: Vec<Work>) -> Vec<Work> {
    let mut merged: Vec<Work> = Vec::new();
    for work in works {
        let same = merged
            .iter_mut()
            .find(|w| title_key(&w.title) == title_key(&work.title));
        match same {
            Some(kept) if rank(&work) > rank(kept) => *kept = work,
            Some(_) => {}
            None => merged.push(work),
        }
    }
    merged
}

/// How good a version is to keep: a DOI and a venue (not a repository) win.
fn rank(work: &Work) -> (bool, bool) {
    (
        work.doi.is_some(),
        work.venue.is_some() && work.kind != PubKind::Other,
    )
}

/// A title in the form two titles are compared in: lowercase words, with
/// accents, punctuation and LaTeX braces ignored.
#[must_use]
pub fn title_key(title: &str) -> String {
    id::words(title).join(" ")
}

#[cfg(test)]
mod tests;

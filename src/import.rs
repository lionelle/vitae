//! One-time migration from a website's `data/*.yml`, the layout vitae grew
//! out of.
//!
//! Every file but one already has vitae's shapes, so it is read with the
//! same code as a data folder. The exception is `publications.yml`, which
//! becomes `publications.bib` here: each entry is written as BibTeX and read
//! back, and the import fails if any field does not survive.

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::model::bib::{self, BibEntry, PubKind, Publication};
use crate::model::{Cv, Private};
use crate::store::Store;

/// The website's publications file.
pub const PUBLICATIONS_YAML: &str = "publications.yml";

/// What an import produced, ready to write into a new data folder.
#[derive(Clone, Debug)]
pub struct Imported {
    /// Everything but publications and contact details, with ids assigned.
    pub cv: Cv,
    /// The publications as a `.bib` file.
    pub bib: String,
    /// `private.yml`, when the source had one.
    pub private: Option<Private>,
}

/// A publication as the website's `publications.yml` holds it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyPublication {
    /// The title.
    title: String,
    /// Authors in order, "Given Family".
    authors: Vec<String>,
    /// The year.
    year: i32,
    /// `YYYY-MM` or `YYYY-MM-DD`.
    date: String,
    /// `conference`, `abstract`, `journal`, `chapter` or `workshop`.
    #[serde(rename = "type")]
    kind: String,
    /// The venue's full name.
    venue: String,
    /// The venue's short name.
    venue_short: Option<String>,
    /// The DOI.
    doi: Option<String>,
    /// An award.
    award: Option<String>,
    /// Short-CV override.
    short: Option<bool>,
    /// Imported and not yet checked.
    review: Option<bool>,
    /// Where the event was.
    location: Option<String>,
    /// When the event was, as written.
    event_dates: Option<String>,
    /// The publisher.
    publisher: Option<String>,
    /// The page range.
    pages: Option<String>,
    /// The page count.
    page_count: Option<u32>,
    /// The editors, as written.
    editors: Option<String>,
    /// The book a chapter is in.
    book: Option<String>,
    /// The chapter number.
    chapter: Option<u32>,
    /// The volume.
    volume: Option<String>,
}

/// Reads the website data folder `src`.
///
/// # Errors
///
/// [`Error::Invalid`] when any file has problems, [`Error::Format`] when
/// `publications.yml` cannot be read, and an error naming the entry when a
/// publication does not survive the trip to BibTeX.
pub fn from_website(src: &Path) -> Result<Imported> {
    let source = Store::new(src);
    let loaded = source.load()?;
    let private = source.load_private()?;
    let legacy = read_legacy(&src.join(PUBLICATIONS_YAML))?;
    let bib = to_bib(&legacy)?;
    Ok(Imported {
        cv: loaded.cv,
        bib,
        private,
    })
}

/// The entries of the website's `publications.yml`; none when it is missing.
fn read_legacy(path: &Path) -> Result<Vec<LegacyPublication>> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_norway::from_str(&text).map_err(|err| Error::format(path, err)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// The publications as one `.bib` file, each checked by reading it back.
fn to_bib(legacy: &[LegacyPublication]) -> Result<String> {
    let mut taken = HashSet::new();
    let mut text = String::new();
    for publication in legacy {
        let entry = publication.to_entry(&mut taken);
        let written = entry.to_bibtex();
        verify(publication, &entry.key, &written)?;
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&written);
    }
    Ok(text)
}

/// Checks that `written` reads back as `publication`.
fn verify(publication: &LegacyPublication, key: &str, written: &str) -> Result<()> {
    let parsed = bib::parse(written);
    let lost = match parsed.publications.first() {
        Some(read) if parsed.problems.is_empty() => publication.lost_in(read),
        _ => vec![format!("{:?}", parsed.problems)],
    };
    if lost.is_empty() {
        return Ok(());
    }
    let message = format!("`{key}` ({}) lost: {}", publication.title, lost.join(", "));
    Err(Error::format(Path::new(PUBLICATIONS_YAML), message))
}

impl LegacyPublication {
    /// The entry type, and `cvtype` when the type alone does not say.
    fn entry_type(&self) -> (&'static str, Option<&str>) {
        match self.kind.as_str() {
            "conference" => ("inproceedings", None),
            "abstract" | "workshop" => ("inproceedings", Some(self.kind.as_str())),
            "journal" => ("article", None),
            "chapter" => ("incollection", None),
            _ => ("misc", Some(self.kind.as_str())),
        }
    }

    /// The publication date: `date` when it agrees with `year`, else `year`.
    fn when(&self) -> Date {
        Date::parse(&self.date)
            .ok()
            .filter(|d| d.year() == self.year)
            .unwrap_or(Date::Year(self.year))
    }

    /// The BibTeX entry, with a key not in `taken` (which it joins).
    fn to_entry(&self, taken: &mut HashSet<String>) -> BibEntry {
        let (entry_type, cvtype) = self.entry_type();
        let key = bib::new_key(&self.authors, self.year, &self.title, taken);
        let mut entry = BibEntry::new(entry_type, &key);
        entry.push("title", self.title.as_str());
        entry.push("author", self.authors.join(" and "));
        self.push_venue(&mut entry);
        self.push_details(&mut entry);
        push_date(&mut entry, self.when());
        entry.push_opt("doi", self.doi.as_deref());
        entry.push_opt("award", self.award.as_deref());
        entry.push_opt("cvtype", cvtype);
        entry.push_opt("cvshort", self.short.map(|s| s.to_string()));
        entry.push_opt(
            "cvreview",
            self.review.filter(|r| *r).map(|r| r.to_string()),
        );
        entry
    }

    /// The venue fields: `journal` or `booktitle`, plus `cvvenue` when a
    /// chapter's venue differs from its book.
    fn push_venue(&self, entry: &mut BibEntry) {
        match (self.kind.as_str(), &self.book) {
            ("journal", _) => entry.push("journal", self.venue.as_str()),
            ("chapter", Some(book)) => {
                entry.push("booktitle", book.as_str());
                if *book != self.venue {
                    entry.push("cvvenue", self.venue.as_str());
                }
            }
            _ => entry.push("booktitle", self.venue.as_str()),
        }
        entry.push_opt("venueshort", self.venue_short.as_deref());
    }

    /// Editors, numbers, pages, publisher and event details.
    fn push_details(&self, entry: &mut BibEntry) {
        entry.push_opt("editor", self.editors.as_deref());
        entry.push_opt("chapter", self.chapter.map(|c| c.to_string()));
        entry.push_opt("volume", self.volume.as_deref());
        entry.push_opt("pages", self.pages.as_deref());
        entry.push_opt("pagetotal", self.page_count.map(|c| c.to_string()));
        entry.push_opt("publisher", self.publisher.as_deref());
        entry.push_opt("location", self.location.as_deref());
        entry.push_opt("eventdates", self.event_dates.as_deref());
    }

    /// The fields of this entry that `read` does not reproduce.
    fn lost_in(&self, read: &Publication) -> Vec<String> {
        let expected_kind = PubKind::from_name(&self.kind).unwrap_or(PubKind::Other);
        let checks: [(&str, bool); 12] = [
            ("title", read.title == self.title),
            ("authors", read.authors == self.authors),
            ("type", read.kind == expected_kind),
            ("date", read.date == self.when()),
            ("venue", read.venue.as_deref() == Some(self.venue.as_str())),
            ("venue_short", read.venue_short == self.venue_short),
            ("doi", read.doi == self.doi.as_deref().map(bib::bare_doi)),
            ("award", read.award == self.award),
            ("short", read.short == self.short),
            ("review", read.review == self.review.unwrap_or(false)),
            ("pages", read.pages == self.pages),
            ("details", self.details_match(read)),
        ];
        checks
            .into_iter()
            .filter(|(_, ok)| !ok)
            .map(|(name, _)| name.to_owned())
            .collect()
    }

    /// Whether the less common fields survived.
    fn details_match(&self, read: &Publication) -> bool {
        read.page_count == self.page_count
            && read.editors == self.editors
            && read.book == self.book.clone().filter(|_| self.kind == "chapter")
            && read.chapter == self.chapter.map(|c| c.to_string())
            && read.volume == self.volume
            && read.publisher == self.publisher
            && read.location == self.location
            && read.event_dates == self.event_dates
    }
}

/// Writes `date` as BibTeX: `year` (and `month`), or `date` for a full day.
fn push_date(entry: &mut BibEntry, date: Date) {
    match date {
        Date::Day { .. } => entry.push("date", date.to_string()),
        Date::Month { year, month } | Date::Named { year, month, .. } => {
            entry.push("year", year.to_string());
            entry.push("month", month.to_string());
        }
        other => entry.push("year", other.year().to_string()),
    }
}

#[cfg(test)]
mod tests;

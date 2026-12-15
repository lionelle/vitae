//! The website's `presentations.yml`, in the shape vitae's talks had before
//! they moved into `publications.bib`: each talk becomes a talk entry,
//! checked by reading it back, and the note becomes `[cv] talks_note`.

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::fsutil::read_optional;
use crate::id;
use crate::model::Entry;
use crate::model::bib::entry::{self, NEW_KEY};
use crate::model::bib::{self, BibEntry, Talk, field, talk};
use crate::store::RETIRED_TALKS;

/// The website's `presentations.yml`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LegacyTalks {
    /// The line the CV printed after the talks.
    #[serde(default)]
    pub(super) note: Option<String>,
    /// The talks, newest first.
    #[serde(default)]
    talks: Vec<LegacyTalk>,
}

/// A talk as the website's `presentations.yml` holds it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyTalk {
    /// An id, which the talk's citation key replaces.
    #[serde(default, rename = "id")]
    _id: Option<String>,
    /// What kind (`Invited Presentation`, `Panelist`).
    #[serde(rename = "type")]
    kind: String,
    /// The speakers as BibTeX names (`Example, Ada and Chen, Dana`).
    speakers: Option<String>,
    /// The title.
    title: String,
    /// Whether the CV quoted the title; every talk's title is quoted now.
    #[serde(default, rename = "quoted")]
    _quoted: bool,
    /// The event, with organiser and place.
    event: String,
    /// When.
    date: Date,
    /// How the date read, when it should read differently.
    when: Option<String>,
    /// The short-CV override.
    short: Option<bool>,
}

/// The website's talks file at `path`; none when it is missing.
///
/// # Errors
///
/// [`Error::Format`] when it does not read as the old talks file.
pub(super) fn read(path: &Path) -> Result<LegacyTalks> {
    let Some(text) = read_optional(path)? else {
        return Ok(LegacyTalks::default());
    };
    serde_norway::from_str(&text).map_err(|err| Error::format(path, err))
}

/// Each talk of `talks` as a `.bib` entry, with a key not in `taken`
/// (which it joins), checked by reading it back.
///
/// # Errors
///
/// [`Error::Format`] naming the talk when a field does not survive.
pub(super) fn to_bib(talks: &LegacyTalks, taken: &mut HashSet<String>) -> Result<Vec<String>> {
    talks.talks.iter().map(|t| t.to_bibtex(taken)).collect()
}

impl LegacyTalk {
    /// The talk as a `.bib` entry with a key not in `taken` (which it
    /// joins), checked by reading it back.
    fn to_bibtex(&self, taken: &mut HashSet<String>) -> Result<String> {
        entry::bibtex_date(self.date).map_err(|m| self.fail(&format!("`date`: {m}")))?;
        let mut entry = self.entry();
        let read = read_back(&entry.to_bibtex()).map_err(|m| self.fail(&m))?;
        let lost = self.lost_in(&read);
        if !lost.is_empty() {
            return Err(self.fail(&format!("lost: {}", lost.join(", "))));
        }
        // Only the key changes from here, which reads back as written.
        entry.key = id::unique(&read.id_base(), taken);
        entry.check().map_err(|m| self.fail(&m))?;
        Ok(entry.to_bibtex())
    }

    /// The talk as a `.bib` entry, keyed [`NEW_KEY`].
    fn entry(&self) -> BibEntry {
        let mut entry = BibEntry::new(talk::ENTRY_TYPE, NEW_KEY);
        entry.push(field::KEYWORDS, talk::KEYWORD);
        entry.push(field::TYPE, self.kind.as_str());
        entry.push(field::TITLE, self.title.as_str());
        entry.push_opt(field::AUTHOR, self.speakers.as_deref());
        entry.push(field::EVENTTITLE, self.event.as_str());
        entry.push_date(self.date);
        entry.push_opt(field::EVENTDATES, self.when.as_deref());
        entry.push_opt(field::CVSHORT, self.short.map(|s| s.to_string()));
        entry
    }

    /// The fields of this talk that `read` does not reproduce. Dates are
    /// compared by when they fall; speakers by whether there are any, since
    /// BibTeX splits and turns the names (`Example, Ada` reads back as `Ada
    /// Example`).
    fn lost_in(&self, read: &Talk) -> Vec<&'static str> {
        let speakers = self
            .speakers
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let checks = [
            ("type", read.kind == self.kind),
            ("speakers", read.speakers.is_empty() != speakers),
            ("title", read.title == self.title),
            ("event", read.event == self.event),
            ("date", read.date.sort_key() == self.date.sort_key()),
            ("when", read.event_dates == self.when),
            ("short", read.short == self.short),
        ];
        let lost = checks.into_iter().filter(|(_, ok)| !ok);
        lost.map(|(name, _)| name).collect()
    }

    /// An [`Error::Format`] about this talk.
    fn fail(&self, message: &str) -> Error {
        let message = format!("`{}`: {message}", self.title);
        Error::format(Path::new(RETIRED_TALKS), message)
    }
}

/// The one talk `bibtex` holds, or what is wrong with it.
fn read_back(bibtex: &str) -> std::result::Result<Talk, String> {
    let parsed = bib::parse(bibtex);
    match parsed.talks.into_iter().next() {
        Some(talk) if parsed.problems.is_empty() => Ok(talk),
        _ => Err(bib::describe(&parsed.problems)),
    }
}

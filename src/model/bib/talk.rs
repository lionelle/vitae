//! Talks in `publications.bib`: the entries whose `keywords` include
//! `talk`, BibLaTeX's own way to sort one file into lists. Zotero and
//! Better BibLaTeX write a presentation as `@unpublished` with an
//! `eventtitle` and a `type`, as vitae writes a new talk too.

use biblatex::Bibliography;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Fields, field, key_base};
use crate::date::Date;
use crate::model::{Entry, entry_id, is_false};
use crate::problem::Checker;

/// The keyword that makes an entry a talk.
pub const KEYWORD: &str = "talk";

/// The entry type a new talk gets, as Zotero writes a presentation.
pub const ENTRY_TYPE: &str = "unpublished";

/// What a talk with no `type` is called.
pub const DEFAULT_KIND: &str = "Presentation";

/// The fields a talk's event is read from, in order.
const EVENT_FIELDS: [&str; 3] = [field::EVENTTITLE, "booktitle", "howpublished"];

/// A talk, lecture or panel, read from one `.bib` entry with LaTeX already
/// resolved.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Talk {
    /// The citation key; doubles as the entry's id.
    pub key: String,
    /// What kind (`Invited Talk`, `Panelist`, `Opening Keynote`), from
    /// `type`; `Presentation` when it has none.
    #[serde(rename = "type")]
    pub kind: String,
    /// The speakers in order, "Given Family"; none for a panel listed
    /// without them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub speakers: Vec<String>,
    /// The title.
    pub title: String,
    /// The event (`eventtitle`, else `booktitle` or `howpublished`).
    pub event: String,
    /// Where it was held (`venue`, else `location` or `address`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// When, for ordering and the short CV's recent-years rule.
    #[schemars(with = "Date")]
    pub date: Date,
    /// How the date reads, when it should read differently
    /// (`November 7–9, 2024`; `eventdates`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_dates: Option<String>,
    /// `true` forces it into the short CV, `false` out; otherwise recent
    /// talks are in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short: Option<bool>,
    /// Imported and not yet checked: left out of the CV and the export.
    #[serde(skip_serializing_if = "is_false")]
    pub review: bool,
}

/// Whether `keywords` (BibLaTeX's list, split on commas or semicolons)
/// holds [`KEYWORD`], in any case.
#[must_use]
pub fn is_talk(keywords: &str) -> bool {
    keywords
        .split([',', ';'])
        .any(|word| word.trim().eq_ignore_ascii_case(KEYWORD))
}

/// Whether the first entry of `bibtex` is a talk (its `keywords`, LaTeX
/// resolved, include [`KEYWORD`]), whether or not it reads as one: for
/// telling a new talk that lacks a field from an entry that is no talk.
#[must_use]
pub fn is_talk_entry(bibtex: &str) -> bool {
    let bib = Bibliography::parse(bibtex).ok();
    let first = bib.as_ref().and_then(|bib| bib.iter().next());
    first.is_some_and(|entry| {
        let key = entry.key.as_str();
        Fields { entry, key }.is_talk()
    })
}

/// Reads a talk from `fields`, recording problems in `check`. `None` when
/// it lacks a title, an event or a date.
pub(super) fn read(fields: &Fields<'_>, check: &mut Checker<'_>) -> Option<Talk> {
    let key = fields.key;
    let title = fields.text("title");
    let event = fields.first(&EVENT_FIELDS);
    let date = fields.date(check);
    let short = fields.flag(field::CVSHORT, check);
    let review = fields.flag(field::CVREVIEW, check).unwrap_or(false);
    if title.is_none() {
        check.error(key, "title", "is missing");
    }
    if event.is_none() {
        check.error(key, field::EVENTTITLE, "is missing");
    }
    Some(Talk {
        key: key.to_owned(),
        kind: fields
            .text(field::TYPE)
            .unwrap_or_else(|| DEFAULT_KIND.to_owned()),
        speakers: fields.authors(),
        title: title?,
        event: event?,
        location: fields.place(),
        date: date?,
        event_dates: fields.text(field::EVENTDATES),
        short,
        review,
    })
}

impl Talk {
    /// The names the key scheme starts from: the speakers, else the kind
    /// (`panelist2024bridge`).
    fn key_names(&self) -> &[String] {
        if self.speakers.is_empty() {
            std::slice::from_ref(&self.kind)
        } else {
            &self.speakers
        }
    }
}

impl Entry for Talk {
    entry_id!(key);
    fn id_base(&self) -> String {
        key_base(self.key_names(), self.date.year(), &self.title)
    }
    fn summary(&self) -> String {
        format!("{}: {}, {}", self.kind, self.title, self.event)
    }
    fn date(&self) -> Option<Date> {
        Some(self.date)
    }
}

#[cfg(test)]
mod tests;

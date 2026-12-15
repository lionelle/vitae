//! Adding and changing publications and talks. They are `.bib` entries,
//! edited as text: a new one is appended, and a changed one replaces only
//! its own text. Fields go by their BibTeX names (`title`, `booktitle`,
//! `award`, `venueshort`, `eventtitle`, `cvshort`, `cvreview`), plus three
//! that vitae reads itself: a paper's `kind` (which sets the entry type and
//! `cvtype`), `date` (written as `date` with a day, else `year`/`month`),
//! and `key` or `id` (the citation key; setting it on an entry renames the
//! entry). A new talk is `@unpublished` with `keywords = {talk}`. Names an
//! entry reads back with (`event`, `speakers`, `venue_short`) are refused,
//! naming the field to set.

use std::collections::HashSet;
use std::hash::BuildHasher;

use biblatex::RawBibliography;
use serde_json::Value;

use super::fields::{Fields, Op};
use super::not_found;
use crate::date::Date;
use crate::error::{Error, Result};
use crate::id;
use crate::model::bib::entry::{self, BibEntry, NEW_KEY};
use crate::model::bib::{self, PubKind, field, talk};
use crate::model::{Entry, Section};

/// The field giving a publication's kind (`conference`, `journal`, …).
pub const KIND: &str = "kind";

/// The field giving a publication's citation key.
pub const KEY: &str = "key";

/// Another name for [`KEY`], as every other section calls it.
pub const ID: &str = "id";

/// The field giving when a publication appeared or a talk was given, as
/// vitae writes it.
pub const DATE: &str = "date";

/// Names an entry reads back with (`vitae list --json`, `vitae query`, the
/// MCP tools; `speakers`, `event`, `when` and `short` are also the old
/// `presentations.yml` names) that are not the BibTeX field to write, with
/// the field each one is: written as they are, they would sit beside it and
/// change nothing.
const READ_NAMES: [(&str, &str); 11] = [
    ("speakers", field::AUTHOR),
    ("event", field::EVENTTITLE),
    ("when", field::EVENTDATES),
    ("short", field::CVSHORT),
    ("event_dates", field::EVENTDATES),
    ("authors", field::AUTHOR),
    ("review", field::CVREVIEW),
    ("venue_short", field::VENUESHORT),
    ("page_count", "pagetotal"),
    ("editors", "editor"),
    ("book", "booktitle"),
];

/// A field the old `presentations.yml` had that talks no longer take.
const QUOTED: &str = "quoted";

/// The fields `date` replaces: a date is written as one of these.
const DATE_FIELDS: [&str; 3] = [DATE, "year", "month"];

/// A field vitae reads on a publication or a talk (besides a publication's
/// kind).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaperField {
    /// Its BibTeX name.
    pub name: &'static str,
    /// What it holds.
    pub help: &'static str,
    /// Whether a new entry needs it.
    pub required: bool,
    /// Whether `vitae add` asks for it; the others are marks an import or a
    /// hand sets.
    pub asked: bool,
}

/// A [`PaperField`].
const fn paper(name: &'static str, help: &'static str, required: bool, asked: bool) -> PaperField {
    PaperField {
        name,
        help,
        required,
        asked,
    }
}

/// The citation key, which papers and talks both have.
const KEY_FIELD: PaperField = paper(
    KEY,
    "The citation key; set on an entry, it renames it.",
    false,
    false,
);

/// The short-CV override, which papers and talks both have.
const CVSHORT_FIELD: PaperField = paper(
    field::CVSHORT,
    "true or false: force it into or out of the short CV.",
    false,
    false,
);

/// The mark of an entry not yet checked, which papers and talks both have.
const CVREVIEW_FIELD: PaperField = paper(
    field::CVREVIEW,
    "true while imported or not yet checked; remove it (null) once checked.",
    false,
    false,
);

/// The fields vitae reads on a publication, besides its kind, in the order
/// `vitae add` asks for them. Any other BibTeX field is kept as it is.
pub const FIELDS: [PaperField; 14] = [
    paper("title", "The title.", true, true),
    paper(
        "author",
        "Authors: `Family, Given and Family, Given`, or a list.",
        true,
        true,
    ),
    paper(
        DATE,
        "When it was published (2026, 2026-03, 2026-03-15); written as `date` with a day, else year and month.",
        true,
        true,
    ),
    paper("booktitle", "The proceedings or book.", false, true),
    paper("journal", "The journal.", false, true),
    paper(
        field::VENUESHORT,
        "The venue's short name (SIGCSE 2026).",
        false,
        true,
    ),
    paper("pages", "The page range.", false, true),
    paper(field::DOI, "The DOI.", false, true),
    paper(field::AWARD, "An award (Best Paper).", false, true),
    KEY_FIELD,
    CVSHORT_FIELD,
    paper(
        field::CVVENUE,
        "The venue as the CV shows it, when not the book or journal.",
        false,
        false,
    ),
    CVREVIEW_FIELD,
    paper(field::OPENALEX, "The OpenAlex work id.", false, false),
];

/// The fields vitae reads on a talk, in the order `vitae add talk` asks
/// for them. Any other BibTeX field is kept as it is.
pub const TALK_FIELDS: [PaperField; 10] = [
    paper(
        field::TYPE,
        "What kind (Invited Talk, Panelist, Opening Keynote); Presentation when left out.",
        false,
        true,
    ),
    paper(field::TITLE, "The title.", true, true),
    paper(
        field::AUTHOR,
        "The speakers: `Family, Given and Family, Given`, or a list; none for a panel.",
        false,
        true,
    ),
    paper(
        field::EVENTTITLE,
        "The event: a conference, seminar or course.",
        true,
        true,
    ),
    paper(field::VENUE, "Where it was held.", false, true),
    paper(
        DATE,
        "When it was given (2026, 2026-03, 2026-03-15).",
        true,
        true,
    ),
    paper(
        field::EVENTDATES,
        "How the date reads, when it should read differently (November 7-9, 2024).",
        false,
        true,
    ),
    KEY_FIELD,
    CVSHORT_FIELD,
    CVREVIEW_FIELD,
];

/// The fields vitae reads on an entry of `section`: [`TALK_FIELDS`] for
/// talks, else [`FIELDS`].
#[must_use]
pub fn fields_of(section: &Section) -> &'static [PaperField] {
    if section.is_talks() {
        &TALK_FIELDS
    } else {
        &FIELDS
    }
}

/// The fields an entry of `section` is written with, as a JSON Schema: a
/// publication's kind and [`FIELDS`], or a talk's [`TALK_FIELDS`].
#[must_use]
pub fn schema(section: &Section) -> Value {
    let text = |help: &str| serde_json::json!({"type": "string", "description": help});
    let mut properties = serde_json::Map::new();
    if !section.is_talks() {
        let kinds = format!("The kind: {}.", PubKind::names());
        properties.insert(KIND.into(), text(&kinds));
    }
    let fields = fields_of(section);
    for field in fields {
        properties.insert(field.name.into(), text(field.help));
    }
    let required: Vec<&str> = fields
        .iter()
        .filter(|f| f.required)
        .map(|f| f.name)
        .collect();
    serde_json::json!({
        "type": "object",
        "description": "Any BibTeX field by name; these are the ones vitae reads.",
        "properties": properties,
        "required": required,
    })
}

/// Adds an entry of `section` (a publication, or a talk) built from
/// `fields` to the `.bib` text `src`, with a key from the key scheme
/// (avoiding `taken`) unless `fields` gives one. A talk starts as
/// `@unpublished` with `keywords = {talk}`, a publication as `@misc` (its
/// `kind` sets the type). Returns the new text and the key.
///
/// # Errors
///
/// [`Error::Usage`] when a value is not text, a date is a term (BibTeX has
/// no form for one), a field is given by its read-back name (`event` for
/// `eventtitle`), a talk is given a `kind`, or the entry does not read
/// back as one of `section`: a paper without a title, author or date, a
/// talk without a title, `eventtitle` or date, or `keywords` that put it in
/// the other section.
pub fn add<S: BuildHasher + Clone>(
    src: &str,
    section: &Section,
    fields: &Fields,
    taken: &HashSet<String, S>,
) -> Result<(String, String)> {
    let entry = if section.is_talks() {
        let mut entry = BibEntry::new(talk::ENTRY_TYPE, NEW_KEY);
        entry.push(field::KEYWORDS, talk::KEYWORD);
        entry
    } else {
        BibEntry::new("misc", NEW_KEY)
    };
    complete(src, section, entry, fields, taken)
}

/// Adds the first entry of `bibtex` (fetched from doi.org, say), tidied,
/// with `fields` set on it, to the `.bib` text `src`. It gets a key from the
/// key scheme unless `fields` gives one. Returns the new text and the key.
///
/// # Errors
///
/// [`Error::Usage`] when `bibtex` holds no entry, and as [`add`].
pub fn add_bibtex<S: BuildHasher + Clone>(
    src: &str,
    bibtex: &str,
    fields: &Fields,
    taken: &HashSet<String, S>,
) -> Result<(String, String)> {
    let papers = &Section::Publications;
    let raw = RawBibliography::parse(bibtex)
        .map_err(|err| usage(papers, format!("the BibTeX does not parse: {}", err.kind)))?;
    let first = raw.entries.first();
    let first = first.ok_or_else(|| usage(papers, "the BibTeX has no entry"))?;
    let plain = bib::plain_entry(bibtex, &first.v);
    let resolved = |err| usage(papers, format!("the BibTeX does not resolve: {err}"));
    let mut entry = plain.map_err(resolved)?;
    tidy(&mut entry);
    complete(src, papers, entry, fields, taken)
}

/// Adds each of `entries` (BibTeX, and fields to set on it) as
/// [`add_bibtex`] does, keys avoiding `taken` and each other. Returns the
/// new text and the keys, in order.
///
/// # Errors
///
/// As [`add_bibtex`], for the first entry that fails.
pub fn add_all<S: BuildHasher + Clone>(
    src: &str,
    entries: &[(String, Fields)],
    taken: &HashSet<String, S>,
) -> Result<(String, Vec<String>)> {
    let mut taken = taken.clone();
    let mut text = src.to_owned();
    let mut keys = Vec::new();
    for (bibtex, fields) in entries {
        let (added, key) = add_bibtex(&text, bibtex, fields, &taken)?;
        text = added;
        taken.insert(key.clone());
        keys.push(key);
    }
    Ok((text, keys))
}

/// Sets `fields` on `entry`, an entry of `section`, checks that it reads
/// back as one, gives it a key, and appends it to `src`.
fn complete<S: BuildHasher + Clone>(
    src: &str,
    section: &Section,
    mut entry: BibEntry,
    fields: &Fields,
    taken: &HashSet<String, S>,
) -> Result<(String, String)> {
    if let Some(kind) = fields.get(KIND) {
        set_kind(&mut entry, section, &text_of(section, KIND, kind)?)?;
    }
    let plain = fields
        .iter()
        .filter(|(n, _)| ![KIND, KEY, ID].contains(&n.as_str()));
    for (name, value) in plain {
        set(&mut entry, section, name, &text_of(section, name, value)?)?;
    }
    // Before the entry is read back, so a value that would end it early
    // is refused as that, not as text that does not parse.
    let refused = |err: String| usage(section, format!("the new entry: {err}"));
    entry.check().map_err(refused)?;
    let base = read_back(&entry, section)?;
    entry.key = match fields.get(KEY).or_else(|| fields.get(ID)) {
        Some(key) => text_of(section, KEY, key)?,
        None => id::unique(&base, &mut taken.clone()),
    };
    entry.check().map_err(refused)?;
    Ok((entry::append(src, &entry.to_bibtex()), entry.key))
}

/// Tidies fetched BibTeX: entry type and field names in lowercase, a month
/// as its number (doi.org writes `month=Mar`, a macro BibTeX does not
/// know), and no `url` that only links the DOI.
fn tidy(entry: &mut BibEntry) {
    entry.entry_type.make_ascii_lowercase();
    for (name, _) in &mut entry.fields {
        name.make_ascii_lowercase();
    }
    if let Some(month) = entry.get("month").and_then(month_number) {
        entry.set("month", &month.to_string());
    }
    if entry.get("url").is_some_and(|url| url.contains("doi.org/")) {
        entry.remove("url");
    }
}

/// The number of a month written as a name (`Mar`, `{March}`).
fn month_number(raw: &str) -> Option<u8> {
    let name = raw.trim_matches(['{', '}', '"']);
    match Date::parse(&format!("{name} 2000")).ok()? {
        Date::Named { month, .. } => Some(month),
        _ => None,
    }
}

/// Reads `entry` back as an entry of `section`, and returns the key the key
/// scheme gives it before clashes: first author (a talk with no speaker:
/// its kind), year, first title word.
///
/// # Errors
///
/// [`Error::Usage`] naming what is missing, or saying the entry reads as a
/// talk when it is not one, or the other way round.
fn read_back(entry: &BibEntry, section: &Section) -> Result<String> {
    let which = entry
        .get(field::DOI)
        .map_or_default(|doi| format!(" ({doi})"));
    let refused = |problems: String| usage(section, format!("the new entry{which}: {problems}"));
    let wanted = section.is_talks();
    let bibtex = entry.to_bibtex();
    if talk::is_talk_entry(&bibtex) != wanted {
        let (keywords, keyword) = (field::KEYWORDS, talk::KEYWORD);
        return Err(refused(if wanted {
            format!("a talk's `{keywords}` must include `{keyword}`")
        } else {
            format!("its `{keywords}` include `{keyword}`, which makes it a talk")
        }));
    }
    let parsed = bib::parse(&bibtex);
    let base = if wanted {
        parsed.talks.first().map(Entry::id_base)
    } else {
        parsed.publications.first().map(Entry::id_base)
    };
    base.ok_or_else(|| refused(bib::describe(&parsed.problems)))
}

/// Applies `ops` to the entry `key` in the `.bib` text `src`, whichever
/// section holds it: `section` names the entry in errors and says whether
/// it may take a `kind`, and the caller checks the entry is in it. Returns
/// the new text and the entry's key, which `ops` may change.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry, [`Error::Usage`] for a
/// push, a removed key, a value that is not text, a term as a date, a field
/// given by its read-back name or a talk's `kind`, and [`Error::Format`]
/// when `src` cannot be parsed.
pub fn update(src: &str, section: &Section, key: &str, ops: &[Op]) -> Result<(String, String)> {
    let located = entry::locate(src, key);
    let located = located.map_err(|err| Error::format(bib::FILE, err))?;
    let located = located.ok_or_else(|| not_found(section, key))?;
    let mut entry = located.entry;
    for op in ops {
        apply(&mut entry, section, key, op)?;
    }
    entry
        .check()
        .map_err(|err| usage(section, format!("`{key}`: {err}")))?;
    let text = entry::splice(src, located.range, &entry.to_bibtex());
    Ok((text, entry.key))
}

/// Applies one change to `entry`, the entry `key` of `section`.
fn apply(entry: &mut BibEntry, section: &Section, key: &str, op: &Op) -> Result<()> {
    match op {
        Op::Set(name, Value::Null) | Op::Unset(name) if is_key_field(name) => Err(usage(
            section,
            format!("`{key}`: the key cannot be removed"),
        )),
        Op::Set(name, Value::Null) | Op::Unset(name) => {
            written_name(section, name)?;
            unset(entry, name);
            Ok(())
        }
        Op::Set(name, value) if is_key_field(name) => {
            entry.key = text_of(section, name, value)?;
            Ok(())
        }
        Op::Set(name, value) if name == KIND => {
            set_kind(entry, section, &text_of(section, name, value)?)
        }
        Op::Set(name, value) => set(entry, section, name, &text_of(section, name, value)?),
        Op::Push(name, _) => Err(usage(section, format!("`{name}` is not a list"))),
    }
}

/// Whether `name` is the citation key's field ([`KEY`] or [`ID`]).
fn is_key_field(name: &str) -> bool {
    name == KEY || name == ID
}

/// Sets the field `name` of an entry of `section` to plain `text`; `date`
/// replaces any date fields, and refuses a term, which BibTeX could only
/// keep the year of.
fn set(entry: &mut BibEntry, section: &Section, name: &str, text: &str) -> Result<()> {
    written_name(section, name)?;
    if name.eq_ignore_ascii_case(DATE) {
        let date = Date::parse(text).and_then(entry::bibtex_date);
        let date = date.map_err(|err| usage(section, format!("`{DATE}`: {err}")))?;
        if matches!(date, Date::Term { .. }) {
            let message = format!(
                "`{DATE}`: a term (`{date}`) has no BibTeX form; give a year, month or day"
            );
            return Err(usage(section, message));
        }
        unset(entry, name);
        entry.push_date(date);
    } else {
        entry.set(name, text);
    }
    Ok(())
}

/// Fails when `name` is how an entry of `section` reads back rather than
/// the BibTeX field it is written as (`event` for `eventtitle`), or is the
/// old talks' `quoted`.
fn written_name(section: &Section, name: &str) -> Result<()> {
    if name.eq_ignore_ascii_case(QUOTED) {
        let message = format!("`{QUOTED}` is gone: a talk's title is always in quotation marks");
        return Err(usage(section, message));
    }
    let read = READ_NAMES
        .iter()
        .find(|(read, _)| name.eq_ignore_ascii_case(read));
    match read {
        Some((read, field)) => Err(usage(
            section,
            format!("`{read}` is `{field}` in the .bib; set `{field}`"),
        )),
        None => Ok(()),
    }
}

/// Removes the field `name`; `date` removes every date field.
fn unset(entry: &mut BibEntry, name: &str) {
    if name.eq_ignore_ascii_case(DATE) {
        for field in DATE_FIELDS {
            entry.remove(field);
        }
    } else {
        entry.remove(name);
    }
}

/// Sets the entry type, and `cvtype`, for the kind called `name`; a talk
/// has no kind (its `type` says what it was).
fn set_kind(entry: &mut BibEntry, section: &Section, name: &str) -> Result<()> {
    if section.is_talks() {
        let message = format!(
            "a talk has no `{KIND}`; its `{}` says what it was",
            field::TYPE
        );
        return Err(usage(section, message));
    }
    let kinds = || format!("no kind `{name}`; kinds are: {}", PubKind::names());
    let kind = PubKind::from_name(name).ok_or_else(|| usage(section, kinds()))?;
    let (entry_type, cvtype) = kind.entry_type();
    entry_type.clone_into(&mut entry.entry_type);
    entry.set(field::CVTYPE, cvtype.unwrap_or_default());
    Ok(())
}

/// A value of the field `name` of an entry of `section` as plain BibTeX
/// text: text, a number, a flag, or a list of names (joined with `and`).
fn text_of(section: &Section, name: &str, value: &Value) -> Result<String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(_) | Value::Bool(_) => Ok(value.to_string()),
        Value::Array(items) => {
            let each = |item| text_of(section, name, item);
            let names: Result<Vec<String>> = items.iter().map(each).collect();
            Ok(names?.join(" and "))
        }
        other => Err(usage(section, format!("`{name}`: `{other}` is not text"))),
    }
}

/// An [`Error::Usage`] about `section` (publications, or talks).
fn usage(section: &Section, message: impl std::fmt::Display) -> Error {
    Error::Usage(format!("{section}: {message}"))
}

#[cfg(test)]
mod tests;

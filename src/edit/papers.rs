//! Adding and changing publications. They are `.bib` entries, edited as
//! text: a new one is appended, and a changed one replaces only its own
//! text. Fields go by their BibTeX names (`title`, `booktitle`, `award`,
//! `venueshort`, `cvshort`, `cvreview`), plus three that vitae reads itself:
//! `kind` (which sets the entry type and `cvtype`), `date` (written as
//! `year`/`month`), and `key` or `id` (the citation key; setting it on an
//! entry renames the entry).

use std::collections::HashSet;
use std::hash::BuildHasher;
use std::path::Path;

use biblatex::RawBibliography;
use serde_json::Value;

use super::fields::{Fields, Op};
use super::not_found;
use crate::date::Date;
use crate::error::{Error, Result};
use crate::model::Section;
use crate::model::bib::entry::{self, BibEntry, NEW_KEY};
use crate::model::bib::{self, PubKind, field};

/// The field giving a publication's kind (`conference`, `journal`, …).
pub const KIND: &str = "kind";

/// The field giving a publication's citation key.
pub const KEY: &str = "key";

/// Another name for [`KEY`], as every other section calls it.
pub const ID: &str = "id";

/// The field giving when a publication appeared, as vitae writes it.
pub const DATE: &str = "date";

/// The fields `date` replaces: a date is written as one of these.
const DATE_FIELDS: [&str; 3] = [DATE, "year", "month"];

/// A field vitae reads on a publication, besides its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaperField {
    /// Its BibTeX name.
    pub name: &'static str,
    /// What it holds.
    pub help: &'static str,
    /// Whether a new publication needs it.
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
        "When it was published (2026, 2026-03); written as year and month.",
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
    paper(
        KEY,
        "The citation key; set on an entry, it renames it.",
        false,
        false,
    ),
    paper(
        field::CVSHORT,
        "true or false: force it into or out of the short CV.",
        false,
        false,
    ),
    paper(
        field::CVVENUE,
        "The venue as the CV shows it, when not the book or journal.",
        false,
        false,
    ),
    paper(
        field::CVREVIEW,
        "true while imported and not yet checked; remove it (null) once checked.",
        false,
        false,
    ),
    paper(field::OPENALEX, "The OpenAlex work id.", false, false),
];

/// The fields a publication is written with, as a JSON Schema: its kind and
/// [`FIELDS`].
#[must_use]
pub fn schema() -> Value {
    let text = |help: &str| serde_json::json!({"type": "string", "description": help});
    let mut properties = serde_json::Map::new();
    let kinds = format!("The kind: {}.", PubKind::names());
    properties.insert(KIND.into(), text(&kinds));
    for field in FIELDS {
        properties.insert(field.name.into(), text(field.help));
    }
    let required: Vec<&str> = FIELDS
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

/// Adds a publication built from `fields` to the `.bib` text `src`, with a
/// key from the key scheme (avoiding `taken`) unless `fields` gives one.
/// Returns the new text and the key.
///
/// # Errors
///
/// [`Error::Usage`] when a value is not text or the entry does not read
/// back as a publication (no title, author or date).
pub fn add<S: BuildHasher + Clone>(
    src: &str,
    fields: &Fields,
    taken: &HashSet<String, S>,
) -> Result<(String, String)> {
    complete(src, BibEntry::new("misc", NEW_KEY), fields, taken)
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
    let raw = RawBibliography::parse(bibtex)
        .map_err(|err| usage(format!("the BibTeX does not parse: {}", err.kind)))?;
    let first = raw.entries.first();
    let first = first.ok_or_else(|| usage("the BibTeX has no entry"))?;
    let plain = bib::plain_entry(bibtex, &first.v);
    let mut entry = plain.map_err(|err| usage(format!("the BibTeX does not resolve: {err}")))?;
    tidy(&mut entry);
    complete(src, entry, fields, taken)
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

/// Sets `fields` on `entry`, gives it a key, and appends it to `src`.
fn complete<S: BuildHasher + Clone>(
    src: &str,
    mut entry: BibEntry,
    fields: &Fields,
    taken: &HashSet<String, S>,
) -> Result<(String, String)> {
    if let Some(kind) = fields.get(KIND) {
        set_kind(&mut entry, &text_of(KIND, kind)?)?;
    }
    let plain = fields
        .iter()
        .filter(|(n, _)| ![KIND, KEY, ID].contains(&n.as_str()));
    for (name, value) in plain {
        set(&mut entry, name, &text_of(name, value)?)?;
    }
    // Before the key scheme reads the entry back, so a value that would
    // end it early is refused as that, not as text that does not parse.
    let refused = |err: String| usage(format!("the new entry: {err}"));
    entry.check().map_err(refused)?;
    entry.key = match fields.get(KEY).or_else(|| fields.get(ID)) {
        Some(key) => text_of(KEY, key)?,
        None => key_for(&entry, taken)?,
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

/// A key for `entry` from the key scheme: first author, year, first title
/// word.
fn key_for<S: BuildHasher + Clone>(entry: &BibEntry, taken: &HashSet<String, S>) -> Result<String> {
    let parsed = bib::parse(&entry.to_bibtex());
    let Some(publication) = parsed.publications.first() else {
        let problems = parsed.problems.iter().map(|p| match &p.field {
            Some(field) => format!("`{field}` {}", p.message),
            None => p.message.clone(),
        });
        let which = entry
            .get(field::DOI)
            .map_or_default(|doi| format!(" ({doi})"));
        let problems = problems.collect::<Vec<_>>().join("; ");
        return Err(usage(format!("the new entry{which}: {problems}")));
    };
    let (authors, year, title) = (
        &publication.authors,
        publication.date.year(),
        &publication.title,
    );
    Ok(bib::new_key(authors, year, title, &mut taken.clone()))
}

/// Applies `ops` to the publication `key` in the `.bib` text `src`. Returns
/// the new text and the entry's key, which `ops` may change.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry, [`Error::Usage`] for a
/// push, a removed key or a value that is not text, and [`Error::Format`]
/// when `src` cannot be parsed.
pub fn update(src: &str, key: &str, ops: &[Op]) -> Result<(String, String)> {
    let located = entry::locate(src, key);
    let located = located.map_err(|err| Error::format(Path::new(bib::FILE), err))?;
    let located = located.ok_or_else(|| not_found(&Section::Publications, key))?;
    let mut entry = located.entry;
    for op in ops {
        match op {
            Op::Set(name, Value::Null) | Op::Unset(name) if is_key_field(name) => {
                return Err(usage(format!("`{key}`: the key cannot be removed")));
            }
            Op::Set(name, Value::Null) | Op::Unset(name) => unset(&mut entry, name),
            Op::Set(name, value) if is_key_field(name) => entry.key = text_of(name, value)?,
            Op::Set(name, value) if name == KIND => set_kind(&mut entry, &text_of(name, value)?)?,
            Op::Set(name, value) => set(&mut entry, name, &text_of(name, value)?)?,
            Op::Push(name, _) => return Err(usage(format!("`{name}` is not a list"))),
        }
    }
    entry
        .check()
        .map_err(|err| usage(format!("`{key}`: {err}")))?;
    let text = entry::splice(src, located.range, &entry.to_bibtex());
    Ok((text, entry.key))
}

/// Whether `name` is the citation key's field ([`KEY`] or [`ID`]).
fn is_key_field(name: &str) -> bool {
    name == KEY || name == ID
}

/// Sets the field `name` to plain `text`; `date` replaces any date fields.
fn set(entry: &mut BibEntry, name: &str, text: &str) -> Result<()> {
    if name.eq_ignore_ascii_case("date") {
        let date = Date::parse(text).map_err(usage)?;
        unset(entry, name);
        entry.push_date(date);
    } else {
        entry.set(name, text);
    }
    Ok(())
}

/// Removes the field `name`; `date` removes every date field.
fn unset(entry: &mut BibEntry, name: &str) {
    if name.eq_ignore_ascii_case("date") {
        for field in DATE_FIELDS {
            entry.remove(field);
        }
    } else {
        entry.remove(name);
    }
}

/// Sets the entry type, and `cvtype`, for the kind called `name`.
fn set_kind(entry: &mut BibEntry, name: &str) -> Result<()> {
    let kind = PubKind::from_name(name)
        .ok_or_else(|| usage(format!("no kind `{name}`; kinds are: {}", PubKind::names())))?;
    let (entry_type, cvtype) = kind.entry_type();
    entry_type.clone_into(&mut entry.entry_type);
    entry.set(field::CVTYPE, cvtype.unwrap_or_default());
    Ok(())
}

/// A value of the field `name` as plain BibTeX text: text, a number, a
/// flag, or a list of names (joined with `and`).
fn text_of(name: &str, value: &Value) -> Result<String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(_) | Value::Bool(_) => Ok(value.to_string()),
        Value::Array(items) => {
            let names: Result<Vec<String>> = items.iter().map(|i| text_of(name, i)).collect();
            Ok(names?.join(" and "))
        }
        other => Err(usage(format!("`{name}`: `{other}` is not text"))),
    }
}

/// An [`Error::Usage`] about publications.
fn usage(message: impl std::fmt::Display) -> Error {
    Error::Usage(format!("publications: {message}"))
}

#[cfg(test)]
mod tests;

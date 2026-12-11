//! Adding and changing publications. They are `.bib` entries, edited as
//! text: a new one is appended, and a changed one replaces only its own
//! text. Fields go by their BibTeX names (`title`, `booktitle`, `award`,
//! `venueshort`, `cvshort`, `cvreview`), plus two that vitae reads itself:
//! `kind` (which sets the entry type) and `date` (written as `year`/`month`).

use std::collections::HashSet;
use std::hash::BuildHasher;
use std::path::Path;

use serde_json::Value;

use super::fields::{Fields, Op};
use crate::date::Date;
use crate::error::{Error, Result};
use crate::model::bib::entry::{self, BibEntry};
use crate::model::bib::{self, PubKind};

/// The field giving a publication's kind (`conference`, `journal`, …).
pub const KIND: &str = "kind";

/// The field giving a new publication's citation key, when it should not
/// get one from the key scheme.
pub const KEY: &str = "key";

/// The fields `date` replaces: a date is written as one of these.
const DATE_FIELDS: [&str; 3] = ["date", "year", "month"];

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
    let mut entry = BibEntry::new("misc", "new");
    let kind = fields
        .get(KIND)
        .map_or_else(|| Ok("other".into()), text_of)?;
    set_kind(&mut entry, &kind)?;
    for (name, value) in fields.iter().filter(|(n, _)| *n != KIND && *n != KEY) {
        set(&mut entry, name, &text_of(value)?)?;
    }
    entry.key = match fields.get(KEY) {
        Some(key) => text_of(key)?,
        None => key_for(&entry, taken)?,
    };
    Ok((entry::append(src, &entry.to_bibtex()), entry.key))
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
        let message = problems.collect::<Vec<_>>().join("; ");
        return Err(Error::Usage(format!("publications: {message}")));
    };
    let (authors, year) = (&publication.authors, publication.date.year());
    Ok(bib::new_key(
        authors,
        year,
        &publication.title,
        &mut taken.clone(),
    ))
}

/// Applies `ops` to the publication `key` in the `.bib` text `src`, and
/// returns the new text.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry, [`Error::Usage`] for a
/// push or a value that is not text, and [`Error::Format`] when `src`
/// cannot be parsed.
pub fn update(src: &str, key: &str, ops: &[Op]) -> Result<String> {
    let located = entry::locate(src, key);
    let located = located.map_err(|err| Error::format(Path::new(bib::FILE), err))?;
    let Some(located) = located else {
        return Err(Error::NotFound {
            section: "publications".into(),
            id: key.to_owned(),
        });
    };
    let mut entry = located.entry;
    for op in ops {
        match op {
            Op::Set(name, Value::Null) | Op::Unset(name) => unset(&mut entry, name),
            Op::Set(name, value) if name == KIND => set_kind(&mut entry, &text_of(value)?)?,
            Op::Set(name, value) => set(&mut entry, name, &text_of(value)?)?,
            Op::Push(name, _) => {
                return Err(Error::Usage(format!(
                    "publications: `{name}` is not a list"
                )));
            }
        }
    }
    Ok(entry::splice(src, located.range, &entry.to_bibtex()))
}

/// Sets the field `name` to plain `text`; `date` replaces any date fields.
fn set(entry: &mut BibEntry, name: &str, text: &str) -> Result<()> {
    if name.eq_ignore_ascii_case("date") {
        let date = Date::parse(text).map_err(|err| Error::Usage(format!("publications: {err}")))?;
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
    let kind = PubKind::from_name(name).ok_or_else(|| {
        let kinds: Vec<&str> = PubKind::ALL.iter().map(|k| k.name()).collect();
        Error::Usage(format!(
            "publications: no kind `{name}`; kinds are: {}",
            kinds.join(", ")
        ))
    })?;
    let (entry_type, cvtype) = kind.entry_type();
    entry_type.clone_into(&mut entry.entry_type);
    entry.set("cvtype", cvtype.unwrap_or_default());
    Ok(())
}

/// A value as the plain text of a BibTeX field: text, a number, a flag, or
/// a list of names (joined with `and`).
fn text_of(value: &Value) -> Result<String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(_) | Value::Bool(_) => Ok(value.to_string()),
        Value::Array(items) => {
            let names: Result<Vec<String>> = items.iter().map(text_of).collect();
            Ok(names?.join(" and "))
        }
        other => Err(Error::Usage(format!("publications: `{other}` is not text"))),
    }
}

#[cfg(test)]
mod tests;

//! Changes to the data folder. Each takes the lock, reads and validates the
//! folder, changes it in memory, checks it again, and writes only the file
//! it changed.

pub mod entries;
pub mod fields;
pub mod papers;

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::model::custom::{CustomSection, Form, Layout, check_name, long_only};
use crate::model::{Cv, Section, bib};
use crate::problem::Problem;
use crate::store::{Loaded, Lock, Store};
use fields::{Fields, Op};

/// The pseudo-section `vitae add` takes for a term taught: it adds an
/// offering to a course.
pub const SEMESTER: &str = "semester";

/// The field naming a semester's course, by id.
pub const COURSE: &str = "course";

/// What a change touched: printed by the CLI, returned by the MCP tools, and
/// passed to hooks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Changed {
    /// The section, by its canonical name.
    pub section: String,
    /// The entries added or changed, by id.
    pub ids: Vec<String>,
    /// The files written, relative to the data folder.
    pub files: Vec<String>,
}

/// Adds an entry built from `fields` to `section` (a name or alias). A
/// service role names its group in `group`; an entry without an `id` gets
/// one. The section [`SEMESTER`] adds a term to the course named in
/// `course`.
///
/// # Errors
///
/// [`Error::Usage`] when the section is unknown or a field is unknown,
/// missing or bad; [`Error::Invalid`] when the result fails `vitae check`;
/// and any read or write error.
pub fn add(store: &Store, section: &str, mut fields: Fields) -> Result<Changed> {
    if section.trim().eq_ignore_ascii_case(SEMESTER) {
        let Some(Value::String(course)) = fields.remove(COURSE) else {
            let message =
                format!("{SEMESTER}: needs a `{COURSE}`, a course id from `vitae list teaching`");
            return Err(Error::Usage(message));
        };
        return add_semester(store, &course, fields);
    }
    change(store, section, Edit::Add(fields))
}

/// Applies `ops` to the entry `id` in `section`. A publication's fields
/// are its BibTeX fields (see [`papers`]).
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry, and otherwise as
/// [`add`].
pub fn update(store: &Store, section: &str, id: &str, ops: &[Op]) -> Result<Changed> {
    change(store, section, Edit::Update(id, ops))
}

/// Ends the entry `id` in `section`: sets its `end` to `date`.
///
/// # Errors
///
/// [`Error::Usage`] when the section's entries have no end, and otherwise
/// as [`update`].
pub fn end(store: &Store, section: &str, id: &str, date: Date) -> Result<Changed> {
    let value = serde_json::to_value(date).map_err(|err| Error::Usage(err.to_string()))?;
    change(store, section, Edit::End(id, value))
}

/// Adds a term (`term`, and an optional `note`) to the offerings of the
/// course `course`.
///
/// # Errors
///
/// As [`update`].
pub fn add_semester(store: &Store, course: &str, offering: Fields) -> Result<Changed> {
    let push = Op::Push("offerings".into(), Value::Object(offering));
    update(store, Section::Teaching.name(), course, &[push])
}

/// A change to one entry.
enum Edit<'a> {
    /// A new entry from these fields.
    Add(Fields),
    /// These changes to the entry with this id.
    Update(&'a str, &'a [Op]),
    /// Setting this entry's `end` to this date.
    End(&'a str, Value),
}

/// Takes the lock, reads the folder, makes the change, checks the result,
/// and writes the one file it changed.
fn change(store: &Store, section: &str, edit: Edit<'_>) -> Result<Changed> {
    let lock = store.lock()?;
    let mut loaded = store.load()?;
    let section = Section::parse(section, &loaded.cv)?;
    let id = if section == Section::Publications {
        change_bib(store, &lock, &mut loaded, edit)?
    } else {
        let id = apply(&mut loaded.cv, &section, edit)?;
        loaded.validate()?;
        store.save_file(&lock, &loaded.cv, &section.file())?;
        id
    };
    Ok(Changed {
        section: section.name().to_owned(),
        ids: vec![id],
        files: vec![section.file()],
    })
}

/// Makes the change to a YAML section in memory, and returns the entry's
/// id.
fn apply(cv: &mut Cv, section: &Section, edit: Edit<'_>) -> Result<String> {
    match edit {
        Edit::Add(fields) => entries::add(cv, section, fields),
        Edit::Update(id, ops) => entries::update(cv, section, id, ops),
        Edit::End(id, date) => {
            if !entries::field_names(cv, section)?
                .iter()
                .any(|f| f == "end")
            {
                return Err(no_end(section));
            }
            entries::update(cv, section, id, &[Op::Set("end".into(), date)])
        }
    }
}

/// The error for ending an entry that has no end.
fn no_end(section: &Section) -> Error {
    Error::Usage(format!("{section}: entries have no end date to set"))
}

/// Makes the change to `publications.bib`, checks the whole folder with
/// it, writes it, and returns the entry's key.
fn change_bib(store: &Store, lock: &Lock, loaded: &mut Loaded, edit: Edit<'_>) -> Result<String> {
    let path = store.path(bib::FILE);
    let src = crate::fsutil::read_optional(&path)?.unwrap_or_default();
    let (text, key) = match edit {
        Edit::Add(fields) => {
            let keys = loaded.cv.publications.iter().map(|p| p.key.clone());
            papers::add(&src, &fields, &keys.collect::<HashSet<_>>())?
        }
        Edit::Update(key, ops) => (papers::update(&src, key, ops)?, key.to_owned()),
        Edit::End(..) => return Err(no_end(&Section::Publications)),
    };
    let parsed = bib::parse(&text);
    let errors: Vec<Problem> = parsed
        .problems
        .into_iter()
        .filter(Problem::is_error)
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    loaded.cv.publications = parsed.publications;
    loaded.validate()?;
    store.write_text(lock, bib::FILE, &text)?;
    Ok(key)
}

/// Rewrites every YAML file in canonical form, writing ids for entries that
/// had none. Returns the files that changed.
///
/// # Errors
///
/// Fails when the folder has errors, or a file cannot be written.
pub fn format(store: &Store) -> Result<Vec<String>> {
    let lock = store.lock()?;
    let loaded = store.load()?;
    store.save(&lock, &loaded.cv)
}

/// What `vitae section new` creates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSection {
    /// The file stem and section name (`programming-skills`).
    pub name: String,
    /// The heading.
    pub title: String,
    /// The layout.
    pub layout: Layout,
    /// Which CVs show it; empty means the long CV only.
    pub forms: Vec<Form>,
    /// The section it follows, by name or alias.
    pub after: Option<String>,
}

/// Creates a user-defined section and returns its file. `after` is stored
/// under the section's canonical name (`talks` becomes `presentations`).
///
/// # Errors
///
/// [`Error::Usage`] when the name is not a lowercase slug, is taken, or
/// `after` names no section; and any read or write error.
pub fn new_section(store: &Store, new: NewSection) -> Result<String> {
    check_name(&new.name).map_err(Error::Usage)?;
    let lock = store.lock()?;
    let loaded = store.load()?;
    if Section::parse(&new.name, &loaded.cv).is_ok() {
        return Err(Error::Usage(format!(
            "there is already a section `{}`",
            new.name
        )));
    }
    let after = new
        .after
        .as_deref()
        .map(|a| Section::parse(a, &loaded.cv))
        .transpose()?;
    let forms = if new.forms.is_empty() {
        long_only()
    } else {
        new.forms
    };
    let section = CustomSection {
        name: new.name,
        title: new.title,
        layout: new.layout,
        forms,
        after: after.map(|section| section.name().to_owned()),
        site: true,
        entries: Vec::new(),
    };
    store.save_section(&lock, &section)?;
    Ok(section.file())
}

#[cfg(test)]
mod tests;

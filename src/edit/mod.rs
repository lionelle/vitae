//! Changes to the data folder. Each takes the lock, reads and validates the
//! folder, changes it in memory, checks it again, and writes only the file
//! it changed.

pub mod entries;
pub mod fields;

use serde::Serialize;
use serde_json::Value;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::model::custom::{CustomSection, Form, Layout, check_name, long_only};
use crate::model::{Cv, Section};
use crate::store::Store;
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
    change(store, section, |cv, section| {
        entries::add(cv, section, fields)
    })
}

/// Applies `ops` to the entry `id` in `section`.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry, and otherwise as
/// [`add`].
pub fn update(store: &Store, section: &str, id: &str, ops: &[Op]) -> Result<Changed> {
    change(store, section, |cv, section| {
        entries::update(cv, section, id, ops)
    })
}

/// Ends the entry `id` in `section`: sets its `end` to `date`.
///
/// # Errors
///
/// [`Error::Usage`] when the section's entries have no end, and otherwise
/// as [`update`].
pub fn end(store: &Store, section: &str, id: &str, date: Date) -> Result<Changed> {
    change(store, section, |cv, section| {
        if !entries::field_names(cv, section)?
            .iter()
            .any(|f| f == "end")
        {
            let message = format!("{section}: entries have no end date to set");
            return Err(Error::Usage(message));
        }
        let value = serde_json::to_value(date).map_err(|err| Error::Usage(err.to_string()))?;
        entries::update(cv, section, id, &[Op::Set("end".into(), value)])
    })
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

/// Takes the lock, reads the folder, runs `edit` on `section`, checks the
/// result, and writes the section's file.
fn change(
    store: &Store,
    section: &str,
    edit: impl FnOnce(&mut Cv, &Section) -> Result<String>,
) -> Result<Changed> {
    let lock = store.lock()?;
    let mut loaded = store.load()?;
    let section = Section::parse(section, &loaded.cv)?;
    let id = edit(&mut loaded.cv, &section)?;
    loaded.validate()?;
    let file = section.file();
    store.save_file(&lock, &loaded.cv, &file)?;
    Ok(Changed {
        section: section.name().to_owned(),
        ids: vec![id],
        files: vec![file],
    })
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

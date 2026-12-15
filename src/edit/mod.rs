//! Changes to the data folder. Each takes the lock, reads and validates the
//! folder, changes it in memory, checks it again, and writes only the file
//! it changed.

pub mod entries;
pub mod fields;
pub mod papers;

use serde::Serialize;
use serde_json::Value;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::fetch::{self, Http};
use crate::model::custom::{CustomSection, Form, Layout, check_name, long_only};
use crate::model::{Cv, Section, bib};
use crate::store::{Loaded, Lock, Store, refuse_errors};
use fields::{Fields, Op};

pub use crate::model::section::{SEMESTER, is_semester};

/// The field naming a semester's course, by id.
pub const COURSE: &str = "course";

/// The field `vitae end` sets.
const END: &str = "end";

/// [`Error::NotFound`] for `id` in `section`.
pub(crate) fn not_found(section: &Section, id: &str) -> Error {
    Error::NotFound {
        section: section.name().to_owned(),
        id: id.to_owned(),
    }
}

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
    if is_semester(section) {
        let Some(Value::String(course)) = fields.remove(COURSE) else {
            let message = format!("{SEMESTER}: needs a `{COURSE}`, the id of a course in teaching");
            return Err(Error::Usage(message));
        };
        return add_semester(store, &course, fields);
    }
    change(store, section, Edit::Add(fields))
}

/// Applies `ops` to the entry `id` in `section`. A publication's or talk's
/// fields are its BibTeX fields (see [`papers`]); changing its `keywords`
/// can move it between the two.
///
/// # Errors
///
/// [`Error::Usage`] when `ops` is empty, [`Error::NotFound`] when there is
/// no such entry, and otherwise as [`add`].
pub fn update(store: &Store, section: &str, id: &str, ops: &[Op]) -> Result<Changed> {
    if ops.is_empty() {
        return Err(Error::Usage(
            "nothing to change: no field set, removed or added to".into(),
        ));
    }
    change(store, section, Edit::Update(id, ops))
}

/// Ends the entry `id` in `section`: sets its `end` to `date`, or to this
/// year when there is none.
///
/// # Errors
///
/// [`Error::Usage`] when the section's entries have no end, and otherwise
/// as [`update`] ([`Error::Internal`] if the date cannot be turned into
/// JSON, which never happens).
pub fn end(store: &Store, section: &str, id: &str, date: Option<Date>) -> Result<Changed> {
    let date = date.unwrap_or_else(|| Date::Year(crate::date::this_year()));
    let value = serde_json::to_value(date).map_err(|err| Error::internal("a date as JSON", err))?;
    change(store, section, Edit::End(id, value))
}

/// Adds a term (`term`, and an optional `note`) to the offerings of the
/// course `course`, keeping them newest first.
///
/// # Errors
///
/// As [`update`].
pub fn add_semester(store: &Store, course: &str, offering: Fields) -> Result<Changed> {
    change(
        store,
        Section::Teaching.name(),
        Edit::Semester(course, offering),
    )
}

/// Adds the publication with DOI `doi` to `section` (which must be the
/// publications): its BibTeX from doi.org, or built from Crossref's
/// metadata, with `fields` (`kind`, `venueshort`, `award`, …) set on it.
///
/// # Errors
///
/// [`Error::Usage`] when `section` is not the publications or the DOI is
/// already there, [`Error::External`] when neither service has it, and
/// otherwise as [`add`].
pub fn add_doi(
    store: &Store,
    http: &dyn Http,
    section: &str,
    doi: &str,
    fields: Fields,
) -> Result<Changed> {
    let cv = store.load()?.cv;
    let parsed = Section::parse(section, &cv)?;
    if parsed != Section::Publications {
        return Err(Error::Usage(format!(
            "a DOI adds a paper, not an entry in {parsed}"
        )));
    }
    if let Some(found) = bib::with_doi(&cv.publications, doi) {
        return Err(doi_taken(doi, &found.key));
    }
    let bibtex = fetch::doi_bibtex(http, doi)?;
    add_bibtex(store, vec![(bibtex, fields)])
}

/// Adds publications from BibTeX (fetched, say), each with fields to set on
/// it, in one change.
///
/// # Errors
///
/// As [`add`]; nothing is written unless every entry is good.
pub fn add_bibtex(store: &Store, entries: Vec<(String, Fields)>) -> Result<Changed> {
    change(
        store,
        Section::Publications.name(),
        Edit::AddBibtex(entries),
    )
}

/// The error for adding a DOI that is already there.
fn doi_taken(doi: &str, key: &str) -> Error {
    Error::Usage(format!(
        "publications: {} is already there, as `{key}`",
        bib::bare_doi(doi)
    ))
}

/// A change to the entries of one section.
enum Edit<'a> {
    /// A new entry from these fields.
    Add(Fields),
    /// New publications from BibTeX, each with fields to set on it.
    AddBibtex(Vec<(String, Fields)>),
    /// These changes to the entry with this id.
    Update(&'a str, &'a [Op]),
    /// Setting this entry's `end` to this date.
    End(&'a str, Value),
    /// A term, from these fields, taught in the course with this id.
    Semester(&'a str, Fields),
}

/// Takes the lock, reads the folder, makes the change, checks the result,
/// and writes the one file it changed.
fn change(store: &Store, section: &str, edit: Edit<'_>) -> Result<Changed> {
    let lock = store.lock()?;
    let mut loaded = store.load()?;
    let section = Section::parse(section, &loaded.cv)?;
    let (section, ids) = if section.is_bib() {
        change_bib(store, &lock, &mut loaded, &section, edit)?
    } else {
        let id = apply(&mut loaded.cv, &section, edit)?;
        loaded.validate()?;
        store.save_file(&lock, &loaded.cv, &section.file())?;
        (section, vec![id])
    };
    Ok(Changed {
        section: section.name().to_owned(),
        ids,
        files: vec![section.file()],
    })
}

/// Makes the change to a YAML section in memory, and returns the entry's
/// id.
fn apply(cv: &mut Cv, section: &Section, edit: Edit<'_>) -> Result<String> {
    match edit {
        Edit::Add(fields) => entries::add(cv, section, fields),
        Edit::AddBibtex(_) => Err(Error::Internal(format!("{section}: BibTeX is for papers"))),
        Edit::Update(id, ops) => entries::update(cv, section, id, ops),
        Edit::End(id, date) => {
            if !entries::field_names(section)?.iter().any(|f| f == END) {
                return Err(no_end(section));
            }
            entries::update(cv, section, id, &[Op::Set(END.into(), date)])
        }
        Edit::Semester(course, fields) => entries::add_offering(cv, course, &fields),
    }
}

/// The error for ending an entry that has no end.
fn no_end(section: &Section) -> Error {
    Error::Usage(format!("{section}: entries have no end date to set"))
}

/// Makes the change to `section`'s entries in `publications.bib`, checks
/// the whole folder with it, writes it, and returns the section the entries
/// are in now (an edit to `keywords` can move one between publications and
/// talks) and the keys of the entries it added or changed.
fn change_bib(
    store: &Store,
    lock: &Lock,
    loaded: &mut Loaded,
    section: &Section,
    edit: Edit<'_>,
) -> Result<(Section, Vec<String>)> {
    let src = crate::fsutil::read_optional(&store.path(bib::FILE))?.unwrap_or_default();
    let (text, keys) = edit_bib(&src, &loaded.cv, section, edit)?;
    let (publications, talks) = read_bib(&text)?;
    let before = std::mem::replace(&mut loaded.cv.publications, publications);
    loaded.cv.talks = talks;
    refuse_repeated_dois(&before, &loaded.cv.publications, &keys)?;
    loaded.validate()?;
    store.write_text(lock, bib::FILE, &text)?;
    let first = keys.first().map_or("", String::as_str);
    let now = [Section::Presentations, Section::Publications]
        .into_iter()
        .find(|s| holds(&loaded.cv, s, first))
        .unwrap_or_else(|| section.clone());
    Ok((now, keys))
}

/// The `.bib` text `src` with `edit` made to `section`'s entries (`cv`'s
/// publications or talks), and the keys of the entries it added or changed.
fn edit_bib(
    src: &str,
    cv: &Cv,
    section: &Section,
    edit: Edit<'_>,
) -> Result<(String, Vec<String>)> {
    let taken = bib::keys(&cv.publications, &cv.talks);
    match edit {
        Edit::Add(fields) => {
            let (text, key) = papers::add(src, section, &fields, &taken)?;
            Ok((text, vec![key]))
        }
        Edit::AddBibtex(_) if *section != Section::Publications => {
            Err(Error::Internal(format!("{section}: BibTeX is for papers")))
        }
        Edit::AddBibtex(entries) => papers::add_all(src, &entries, &taken),
        Edit::Update(key, _) if !holds(cv, section, key) => Err(not_found(section, key)),
        Edit::Update(key, ops) => {
            let (text, key) = papers::update(src, section, key, ops)?;
            Ok((text, vec![key]))
        }
        Edit::End(..) => Err(no_end(section)),
        Edit::Semester(..) => Err(Error::Internal(format!("{section}: no semesters"))),
    }
}

/// Whether `section` (publications, or talks) of `cv` has an entry with key
/// `key`.
fn holds(cv: &Cv, section: &Section, key: &str) -> bool {
    if section.is_talks() {
        cv.talks.iter().any(|t| t.key == key)
    } else {
        cv.publications.iter().any(|p| p.key == key)
    }
}

/// The publications and talks in the `.bib` text `text`.
///
/// # Errors
///
/// [`Error::Invalid`] listing what does not read.
fn read_bib(text: &str) -> Result<(Vec<bib::Publication>, Vec<bib::Talk>)> {
    let parsed = bib::parse(text);
    refuse_errors(&parsed.problems)?;
    Ok((parsed.publications, parsed.talks))
}

/// Fails when the change made a DOI repeat: one of the entries in `keys`
/// shares its DOI with more entries `after` the change than `before` it
/// (so DOIs already repeated by hand do not block unrelated edits).
fn refuse_repeated_dois(
    before: &[bib::Publication],
    after: &[bib::Publication],
    keys: &[String],
) -> Result<()> {
    for publication in after.iter().filter(|p| keys.contains(&p.key)) {
        let Some(doi) = publication.doi.as_deref().map(bib::doi_key) else {
            continue;
        };
        let has_doi =
            |p: &&bib::Publication| p.doi.as_deref().map(bib::doi_key) == Some(doi.clone());
        if after.iter().filter(has_doi).count() > before.iter().filter(has_doi).count().max(1) {
            let other = after
                .iter()
                .filter(|p| p.key != publication.key)
                .find(has_doi);
            return Err(doi_taken(&doi, other.map_or("", |p| p.key.as_str())));
        }
    }
    Ok(())
}

/// Fails when `name` is a section in `cv` already, or reserved for vitae.
fn refuse_taken(cv: &Cv, name: &str) -> Result<()> {
    if Section::parse(name, cv).is_ok() {
        return Err(Error::Usage(format!("there is already a section `{name}`")));
    }
    if Section::is_reserved(name) {
        let message = format!("`{name}` is reserved for vitae; pick another name");
        return Err(Error::Usage(message));
    }
    Ok(())
}

/// Rewrites every YAML file in canonical form, writing ids for entries that
/// had none, and refreshes the schemas in `.schema/` (field names change
/// between versions). Returns the data files that changed.
///
/// # Errors
///
/// Fails when the folder has errors, or a file cannot be written.
pub fn format(store: &Store) -> Result<Vec<String>> {
    let lock = store.lock()?;
    let loaded = store.load()?;
    store.write_schemas(&lock)?;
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

/// Creates a user-defined section, and returns what changed (its name, and
/// its file). `after` is stored under the section's canonical name (`talks`
/// becomes `presentations`).
///
/// # Errors
///
/// [`Error::Usage`] when the name is not a lowercase slug, is taken or
/// reserved, or `after` names no section; and any read or write error.
pub fn new_section(store: &Store, new: NewSection) -> Result<Changed> {
    check_name(&new.name).map_err(Error::Usage)?;
    let lock = store.lock()?;
    let loaded = store.load()?;
    refuse_taken(&loaded.cv, &new.name)?;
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
    Ok(Changed {
        files: vec![section.file()],
        section: section.name,
        ids: Vec::new(),
    })
}

#[cfg(test)]
mod tests;

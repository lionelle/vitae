//! Adding, changing and ending entries in the YAML sections, whatever their
//! type: `dispatch` reaches each section's list, and a `Visit` does the
//! work on it.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::fields::{self, Fields, Op};
use super::{COURSE, is_semester, not_found, papers};
use crate::error::{Error, Result};
use crate::id;
use crate::model::custom::CustomEntry;
use crate::model::service::{Role, ServiceGroup};
use crate::model::teaching::Offering;
use crate::model::{Cv, Entry, Section};

/// The pseudo-field that names a service role's group.
pub const GROUP: &str = "group";

/// What an entry type needs for the edits here.
trait Item: Entry + Serialize + DeserializeOwned + JsonSchema {}

impl<T: Entry + Serialize + DeserializeOwned + JsonSchema> Item for T {}

/// Something done to one section's list of entries, whatever their type.
trait Visit {
    /// What it gives back.
    type Out;

    /// Does it to `entries`.
    fn visit<E: Item>(self, entries: &mut Vec<E>) -> Result<Self::Out, String>;
}

/// Which service group a change works in. Other sections have one list.
#[derive(Clone, Copy, Debug)]
enum Target<'a> {
    /// No particular group (a throwaway list), for reading the entry type.
    Any,
    /// The group holding this role.
    Entry(&'a str),
    /// The group with this name, created when there is none.
    Group(&'a str),
}

/// Runs `visit` on the list `section` keeps its entries in.
fn dispatch<V: Visit>(
    cv: &mut Cv,
    section: &Section,
    target: Target<'_>,
    visit: V,
) -> Result<V::Out> {
    let done = match section {
        Section::Education => visit.visit(&mut cv.profile.education),
        Section::Certifications => visit.visit(&mut cv.profile.certifications),
        Section::Employment => visit.visit(&mut cv.employment),
        Section::Teaching => visit.visit(&mut cv.teaching),
        Section::Advising => visit.visit(&mut cv.advising.committees),
        Section::Grants => visit.visit(&mut cv.grants.items),
        Section::Projects => visit.visit(&mut cv.projects),
        Section::News => visit.visit(&mut cv.news),
        Section::Service => match group(&mut cv.service, target)? {
            Some(group) => visit.visit(&mut group.roles),
            None => visit.visit(&mut Vec::<Role>::new()),
        },
        Section::Custom(name) => match (cv.custom.iter_mut().find(|s| s.name == *name), target) {
            (Some(custom), _) => visit.visit(&mut custom.entries),
            (None, Target::Any) => visit.visit(&mut Vec::<CustomEntry>::new()),
            (None, _) => return Err(not_found(section, name)),
        },
        Section::Publications | Section::Presentations => {
            return Err(Error::Internal(format!(
                "{section}: kept in the .bib, not YAML"
            )));
        }
    };
    done.map_err(|message| Error::Usage(format!("{section}: {message}")))
}

/// The service group `target` names, created when it is new; `None` for
/// [`Target::Any`].
fn group<'a>(
    groups: &'a mut Vec<ServiceGroup>,
    target: Target<'_>,
) -> Result<Option<&'a mut ServiceGroup>> {
    let index = match target {
        Target::Any => return Ok(None),
        Target::Entry(id) => groups
            .iter()
            .position(|g| g.roles.iter().any(|r| r.id == id))
            .ok_or_else(|| not_found(&Section::Service, id))?,
        Target::Group(name) => groups
            .iter()
            .position(|g| g.group == name)
            .unwrap_or_else(|| {
                groups.push(ServiceGroup {
                    group: name.to_owned(),
                    roles: Vec::new(),
                });
                groups.len() - 1
            }),
    };
    Ok(groups.get_mut(index))
}

/// Builds an entry from fields and inserts it.
struct Add {
    /// The new entry's fields.
    fields: Fields,
    /// Ids already used in the section, which the new one must avoid.
    taken: HashSet<String>,
}

impl Visit for Add {
    type Out = String;

    fn visit<E: Item>(mut self, entries: &mut Vec<E>) -> Result<String, String> {
        let mut entry: E = fields::build(&self.fields)?;
        if entry.id().is_empty() {
            entry.set_id(id::unique(&entry.id_base(), &mut self.taken));
        }
        let id = entry.id().to_owned();
        entries.insert(insert_at(entries, &entry), entry);
        Ok(id)
    }
}

/// Where `entry` goes so a newest-first list stays that way: before the
/// first entry that sorts after it, or last when it has no date.
pub(crate) fn insert_at<E: Entry>(entries: &[E], entry: &E) -> usize {
    let Some(key) = order_key(entry) else {
        return entries.len();
    };
    let later = entries
        .iter()
        .position(|e| order_key(e).is_some_and(|k| k < key));
    later.unwrap_or(entries.len())
}

/// How a newest-first list orders `entry`: ongoing entries (a current job)
/// above ended ones, then by date; `None` when it has no date.
fn order_key<E: Entry>(entry: &E) -> Option<(bool, (i32, u8, u8))> {
    entry.date().map(|date| (entry.ongoing(), date.sort_key()))
}

/// Applies field changes to one entry.
struct Update<'a> {
    /// The entry's id.
    id: &'a str,
    /// The changes.
    ops: &'a [Op],
}

impl Visit for Update<'_> {
    type Out = String;

    fn visit<E: Item>(self, entries: &mut Vec<E>) -> Result<String, String> {
        let entry = entries.iter_mut().find(|e| e.id() == self.id);
        let entry = entry.ok_or_else(|| format!("no entry with id `{}`", self.id))?;
        let changed = fields::apply(entry, self.ops);
        let mut changed: E = changed.map_err(|err| format!("`{}`: {err}", self.id))?;
        if changed.id().is_empty() {
            changed.set_id(self.id.to_owned());
        }
        let id = changed.id().to_owned();
        *entry = changed;
        Ok(id)
    }
}

/// Reads the JSON Schema of the section's entry type.
struct Schema;

impl Visit for Schema {
    type Out = Value;

    fn visit<E: Item>(self, _: &mut Vec<E>) -> Result<Value, String> {
        Ok(fields::schema::<E>())
    }
}

/// The JSON Schema of one entry in `section`; for service roles it has the
/// role's fields only (the group is asked for separately).
///
/// # Errors
///
/// [`Error::Internal`] for publications and talks, which are not YAML (callers
/// handle them first).
pub fn schema(section: &Section) -> Result<Value> {
    dispatch(&mut Cv::default(), section, Target::Any, Schema)
}

/// The JSON Schema of a new entry in `section` (a name, alias or singular,
/// or `semester`): its fields, which are required and what each means. A
/// semester adds the course it is of, and a service role its group;
/// publications and talks take the BibTeX fields vitae reads.
///
/// # Errors
///
/// When the section is unknown.
pub fn add_schema(cv: &Cv, section: &str) -> Result<Value> {
    if is_semester(section) {
        let offering = fields::schema::<Offering>();
        return Ok(with_field(offering, COURSE, "The course's id."));
    }
    match Section::parse(section, cv)? {
        section if section.is_bib() => Ok(papers::schema(&section)),
        Section::Service => {
            let help = "Where the role is held (an existing group, or a new one).";
            Ok(with_field(schema(&Section::Service)?, GROUP, help))
        }
        section => schema(&section),
    }
}

/// `schema` with a required text field `name` described by `help`.
fn with_field(mut schema: Value, name: &str, help: &str) -> Value {
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        let property = serde_json::json!({"type": "string", "description": help});
        properties.insert(name.into(), property);
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.push(Value::from(name));
    }
    schema
}

/// Adds an entry built from `fields` to `section` in `cv`, and returns its
/// id. A service role names its group in the `group` field.
///
/// # Errors
///
/// [`Error::Usage`] when a field is unknown, missing or bad, or a service
/// role has no group.
pub fn add(cv: &mut Cv, section: &Section, mut fields: Fields) -> Result<String> {
    let taken = cv.views(section).into_iter().map(|v| v.id).collect();
    let group = match (section, fields.remove(GROUP)) {
        (Section::Service, Some(Value::String(name))) => name,
        (Section::Service, _) => return Err(Error::Usage(needs_group(cv))),
        (_, Some(_)) => return Err(Error::Usage(format!("{section}: no field `{GROUP}`"))),
        (_, None) => String::new(),
    };
    dispatch(cv, section, Target::Group(&group), Add { fields, taken })
}

/// Adds a term built from `fields` (`term`, and an optional `note`) to the
/// offerings of the course `course` in `cv`, newest first. Returns the
/// course's id.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such course, and [`Error::Usage`]
/// when a field is unknown, missing or bad.
pub fn add_offering(cv: &mut Cv, course: &str, fields: &Fields) -> Result<String> {
    let teaching = Section::Teaching;
    let found = cv.teaching.iter_mut().find(|c| c.id == course);
    let found = found.ok_or_else(|| not_found(&teaching, course))?;
    let offering: Offering = fields::build(fields)
        .map_err(|err| Error::Usage(format!("{teaching}: `{course}`: {err}")))?;
    let term = offering.term.sort_key();
    let at = found
        .offerings
        .iter()
        .position(|o| o.term.sort_key() < term);
    found
        .offerings
        .insert(at.unwrap_or(found.offerings.len()), offering);
    Ok(found.id.clone())
}

/// The message for a service role added without a group.
fn needs_group(cv: &Cv) -> String {
    let groups: Vec<&str> = cv.service.iter().map(|g| g.group.as_str()).collect();
    if groups.is_empty() {
        return format!("service: a role needs a `{GROUP}` (where it was held)");
    }
    format!(
        "service: a role needs a `{GROUP}`, such as {}",
        groups.join(", ")
    )
}

/// Applies `ops` to the entry `id` in `section` of `cv`, and returns its id
/// (which `ops` may change). Setting a service role's `group` moves it.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry, and [`Error::Usage`]
/// when a change is bad.
pub fn update(cv: &mut Cv, section: &Section, id: &str, ops: &[Op]) -> Result<String> {
    if !cv.views(section).iter().any(|v| v.id == id) {
        return Err(not_found(section, id));
    }
    let (moves, ops): (Vec<Op>, Vec<Op>) = ops.iter().cloned().partition(|op| op.field() == GROUP);
    if *section != Section::Service && !moves.is_empty() {
        return Err(Error::Usage(format!("{section}: no field `{GROUP}`")));
    }
    let id = dispatch(cv, section, Target::Entry(id), Update { id, ops: &ops })?;
    match moves.last() {
        Some(Op::Set(_, Value::String(name))) => move_role(&mut cv.service, &id, name),
        Some(_) => Err(Error::Usage(needs_group(cv))),
        None => Ok(id),
    }
}

/// Moves the role `id` to the group `name` (created when new) in date
/// order, dropping the group it left if that is now empty. Returns the id.
fn move_role(groups: &mut Vec<ServiceGroup>, id: &str, name: &str) -> Result<String> {
    let holds = |g: &ServiceGroup| g.group != name && g.roles.iter().any(|r| r.id == id);
    let Some(from) = groups.iter().position(holds) else {
        return Ok(id.to_owned());
    };
    let role = groups.get_mut(from).and_then(|g| {
        let at = g.roles.iter().position(|r| r.id == id)?;
        Some(g.roles.remove(at))
    });
    if groups.get(from).is_some_and(|g| g.roles.is_empty()) {
        groups.remove(from);
    }
    if let (Some(role), Some(target)) = (role, group(groups, Target::Group(name))?) {
        let at = insert_at(&target.roles, &role);
        target.roles.insert(at, role);
    }
    Ok(id.to_owned())
}

/// The fields an entry in `section` has, in order.
///
/// # Errors
///
/// [`Error::Internal`] for publications and talks, which are not YAML (callers
/// handle them first).
pub fn field_names(section: &Section) -> Result<Vec<String>> {
    Ok(fields::property_names(&schema(section)?))
}

#[cfg(test)]
mod tests;

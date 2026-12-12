//! What each MCP tool does, as plain functions over the library: the server
//! in [`super::server`] only parses arguments and wraps results. Every tool
//! that changes the data goes through the same edit functions as the CLI
//! (so the same validation), then fires the hooks and returns their runs.

use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::date::{Date, this_year};
use crate::edit::fields::{Fields, Op};
use crate::edit::{self, Changed, NewSection, entries};
use crate::error::{Error, Result};
use crate::fetch::{Http, Work};
use crate::hooks::{self, Event, HookEvent, Ran};
use crate::model::Section;
use crate::model::custom::{Form, Layout};
use crate::query::{self, Filter};
use crate::store::Store;
use crate::{check, export, pubs, render};

/// What the tools work on.
pub struct Ctx<'a> {
    /// The data folder.
    pub store: &'a Store,
    /// The web, for DOIs and OpenAlex.
    pub http: &'a dyn Http,
    /// Whether to fire hooks after a change (not inside a hook).
    pub hooks: bool,
}

/// A change, and the hooks it fired.
#[derive(Debug, Serialize)]
struct Done {
    /// What changed.
    changed: Changed,
    /// The hooks that ran, with their output.
    hooks: Vec<Ran>,
}

impl Ctx<'_> {
    /// The hooks for `event`, unless hooks are off; a `vitae.toml` that
    /// cannot be read leaves them unrun (the change is made).
    fn fire(&self, event: &Event) -> Vec<Ran> {
        if !self.hooks {
            return Vec::new();
        }
        hooks::fire(self.store, event).unwrap_or_default()
    }

    /// `changed`, with the hooks it fired, as JSON.
    fn done(&self, changed: Changed) -> Result<Value> {
        let hooks = self.fire(&Event::change(&changed));
        to_json(&Done { changed, hooks })
    }
}

/// `value` as JSON.
fn to_json<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|err| Error::Usage(err.to_string()))
}

/// `vitae check`: every problem, and how many entries there are.
///
/// # Errors
///
/// Only if the report cannot be serialised.
pub fn check(ctx: &Ctx<'_>) -> Result<Value> {
    let report = check::check(ctx.store, std::env::var_os("PATH").as_deref());
    let problems: Vec<String> = report.problems.iter().map(ToString::to_string).collect();
    Ok(json!({
        "ok": report.errors() == 0,
        "errors": report.errors(),
        "warnings": report.warnings(),
        "entries": report.entries,
        "problems": problems,
    }))
}

/// Every section, with its entry count and, for a user-defined one, its
/// title.
///
/// # Errors
///
/// When the folder has errors.
pub fn list_sections(ctx: &Ctx<'_>) -> Result<Value> {
    to_json(&query::overview(&ctx.store.load()?.cv))
}

/// A section's name or alias.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SectionRequest {
    /// The section: a name (`presentations`), an alias (`talks`), a singular
    /// (`talk`), or a user-defined section's name.
    pub section: String,
}

/// The JSON Schema of one entry in a section: its fields, which are
/// required, and what each means.
///
/// # Errors
///
/// When the section is unknown, or is the publications (BibTeX).
pub fn describe_section(ctx: &Ctx<'_>, request: &SectionRequest) -> Result<Value> {
    let cv = ctx.store.load()?.cv;
    let section = Section::parse(&request.section, &cv)?;
    if section == Section::Publications {
        return Ok(json!({
            "fields": "BibTeX field names (title, author, booktitle, journal, pages, doi, award, venueshort, cvshort), plus `kind` (conference, abstract, workshop, journal, chapter, other), `date` and `key`",
        }));
    }
    entries::schema(&section)
}

/// Which entries to list.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct QueryRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// Only entries dated this year or later (ongoing ones are kept).
    #[serde(default)]
    pub since: Option<i32>,
    /// Only entries containing this text in any field.
    #[serde(default)]
    pub text: Option<String>,
}

/// A section's entries, each with its id, date, one-line summary and
/// every field.
///
/// # Errors
///
/// When the folder has errors or the section is unknown.
pub fn query(ctx: &Ctx<'_>, request: &QueryRequest) -> Result<Value> {
    let cv = ctx.store.load()?.cv;
    let section = Section::parse(&request.section, &cv)?;
    let filter = Filter {
        since: request.since,
        text: request.text.clone(),
    };
    to_json(&query::query(&cv, &section, &filter))
}

/// One entry.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct EntryRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// The entry's id (a publication's citation key).
    pub id: String,
}

/// One entry, by id.
///
/// # Errors
///
/// [`Error::NotFound`] when there is no such entry.
pub fn get_entry(ctx: &Ctx<'_>, request: &EntryRequest) -> Result<Value> {
    let cv = ctx.store.load()?.cv;
    let section = Section::parse(&request.section, &cv)?;
    let view = cv.views(&section).into_iter().find(|v| v.id == request.id);
    let view = view.ok_or_else(|| edit::not_found(&section, &request.id))?;
    to_json(&view)
}

/// A new entry.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddRequest {
    /// The section (name, alias or singular), or `semester` to add a term to
    /// a course (fields `course`, `term`, `note`).
    pub section: String,
    /// The entry's fields by name (see `describe_section`). A service role
    /// also names its `group`. An `id` is made when none is given.
    pub fields: Fields,
}

/// Adds an entry, checks the folder, writes the section's file, and fires
/// the hooks.
///
/// # Errors
///
/// When a field is unknown, missing or bad, or the result fails the check.
pub fn add_entry(ctx: &Ctx<'_>, request: AddRequest) -> Result<Value> {
    ctx.done(edit::add(ctx.store, &request.section, request.fields)?)
}

/// Changes to an entry.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// Fields to set; `null` removes a field. Setting a service role's
    /// `group` moves it.
    #[serde(default)]
    pub set: Fields,
    /// Values to append to list fields (`bullets`, `notes`, `offerings`).
    #[serde(default)]
    pub push: Fields,
}

/// Changes an entry's fields, checks, writes and fires the hooks.
///
/// # Errors
///
/// [`Error::NotFound`] for a missing entry, and as [`add_entry`].
pub fn update_entry(ctx: &Ctx<'_>, request: UpdateRequest) -> Result<Value> {
    let pushes = request.push.into_iter().map(|(f, v)| Op::Push(f, v));
    let ops: Vec<Op> = Op::from_fields(request.set)
        .into_iter()
        .chain(pushes)
        .collect();
    if ops.is_empty() {
        return Err(Error::Usage(
            "nothing to change: give `set` or `push`".into(),
        ));
    }
    ctx.done(edit::update(
        ctx.store,
        &request.section,
        &request.id,
        &ops,
    )?)
}

/// An entry to end.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct EndRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// The end date (`2026`, `2026-05`, `Spring 2026`); this year when left
    /// out.
    #[serde(default)]
    pub date: Option<String>,
}

/// Sets an entry's `end`, checks, writes and fires the hooks.
///
/// # Errors
///
/// When the date is bad, the section's entries have no end, or as
/// [`update_entry`].
pub fn end_entry(ctx: &Ctx<'_>, request: &EndRequest) -> Result<Value> {
    let date = match &request.date {
        Some(text) => Date::parse(text).map_err(Error::Usage)?,
        None => Date::Year(this_year()),
    };
    ctx.done(edit::end(ctx.store, &request.section, &request.id, date)?)
}

/// A new user-defined section.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SectionNewRequest {
    /// Its name and file name: a lowercase slug (`programming-skills`).
    pub name: String,
    /// Its heading (`Programming Skills`).
    pub title: String,
    /// `categories` (label + items), `list` (title + details) or `dated`
    /// (title, org, dates, details).
    pub layout: Layout,
    /// Which CVs show it (`long`, `short`, `resume`); the long one when left
    /// out.
    #[serde(default)]
    pub forms: Vec<Form>,
    /// The section it follows in the CV.
    #[serde(default)]
    pub after: Option<String>,
}

/// Creates a user-defined section, and fires the hooks.
///
/// # Errors
///
/// When the name is taken, reserved or not a slug, or `after` is unknown.
pub fn create_section(ctx: &Ctx<'_>, request: SectionNewRequest) -> Result<Value> {
    let new = NewSection {
        name: request.name,
        title: request.title,
        layout: request.layout,
        forms: request.forms,
        after: request.after,
    };
    ctx.done(edit::new_section(ctx.store, new)?)
}

/// A paper to add by DOI.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct DoiRequest {
    /// The DOI, bare or as a link.
    pub doi: String,
    /// Fields to set on it: `venueshort`, `award`, `kind`, `cvshort`, ….
    #[serde(default)]
    pub fields: Fields,
}

/// Adds a paper from doi.org's BibTeX (or Crossref's metadata), and fires
/// the hooks.
///
/// # Errors
///
/// When the DOI is already there or unknown, or the network fails.
pub fn add_paper_from_doi(ctx: &Ctx<'_>, request: DoiRequest) -> Result<Value> {
    let section = Section::Publications.name();
    let changed = edit::add_doi(ctx.store, ctx.http, section, &request.doi, request.fields)?;
    ctx.done(changed)
}

/// What to import from OpenAlex.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ImportRequest {
    /// Only works published this year or later.
    #[serde(default)]
    pub since: Option<i32>,
    /// List the new works and the BibTeX they would add, and write nothing.
    #[serde(default)]
    pub dry_run: bool,
    /// Import only these new works, by OpenAlex id (`W…`); all new ones
    /// when left out.
    #[serde(default)]
    pub works: Option<Vec<String>>,
}

/// The author's new works on OpenAlex: listed (`dry_run`), or imported
/// marked `cvreview`, firing the hooks.
///
/// # Errors
///
/// When there is no OpenAlex id, OpenAlex fails, or an entry does not read.
pub fn pubs_import(ctx: &Ctx<'_>, request: &ImportRequest) -> Result<Value> {
    let candidates = pubs::candidates(ctx.store, ctx.http, None, request.since)?;
    let found = candidates.len();
    let wanted = |work: &Work| {
        let ids = request.works.as_ref();
        ids.is_none_or(|ids| work.openalex.as_ref().is_some_and(|id| ids.contains(id)))
    };
    let works: Vec<Work> = pubs::new_works(candidates)
        .into_iter()
        .filter(wanted)
        .collect();
    if request.dry_run || works.is_empty() {
        let bibtex = pubs::preview(ctx.store, ctx.http, &works)?;
        return Ok(json!({"found": found, "new": works, "bibtex": bibtex}));
    }
    ctx.done(pubs::import(ctx.store, ctx.http, &works)?)
}

/// What to render.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct RenderRequest {
    /// `long`, `short`, `resume`, or a template in the data folder's
    /// `templates/`.
    pub template: String,
    /// Include phone, email and address from `private.yml`.
    #[serde(default)]
    pub contact: bool,
    /// Write the `.tex` and stop (no LaTeX needed).
    #[serde(default)]
    pub tex_only: bool,
}

/// Renders a CV to `<data>/out/`, fires the render hooks, and returns the
/// file written.
///
/// # Errors
///
/// When the folder has errors, the template is unknown, or LaTeX fails.
pub fn render(ctx: &Ctx<'_>, request: &RenderRequest) -> Result<Value> {
    let loaded = ctx.store.load()?;
    let options = render::Options {
        template: request.template.clone(),
        contact: request.contact,
        out_dir: None,
        tex_only: request.tex_only,
        year: this_year(),
    };
    let written = render::render(ctx.store, &loaded, &options)?;
    let hooks = ctx.fire(&Event::wrote(HookEvent::Render, &written));
    Ok(json!({"file": written, "hooks": hooks}))
}

/// Where to export.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ExportRequest {
    /// Write the export to this file (and fire the export hooks if it
    /// changed); return it when left out.
    #[serde(default)]
    pub to: Option<PathBuf>,
}

/// The public JSON snapshot: returned, or written to `to`.
///
/// # Errors
///
/// When the folder has errors, or the file cannot be written.
pub fn export(ctx: &Ctx<'_>, request: &ExportRequest) -> Result<Value> {
    let Some(path) = &request.to else {
        let text = export::snapshot(ctx.store)?;
        return serde_json::from_str(&text).map_err(|err| Error::Usage(err.to_string()));
    };
    let changed = export::write_to(ctx.store, path)?;
    let hooks = if changed {
        ctx.fire(&Event::wrote(HookEvent::Export, path))
    } else {
        Vec::new()
    };
    Ok(json!({"file": path, "changed": changed, "hooks": hooks}))
}

#[cfg(test)]
mod tests;

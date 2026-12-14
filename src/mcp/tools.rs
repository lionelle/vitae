//! What each MCP tool does, as plain functions over the library: the server
//! in [`super::server`] only parses arguments and wraps results. Every tool
//! that changes the data goes through the same edit functions as the CLI
//! (so the same validation), then fires the hooks and returns their runs.
//! Every result is a JSON object, as MCP's structured content must be.

use std::path::{Component, Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::date::Date;
use crate::edit::fields::{self, Fields, Op};
use crate::edit::{self, COURSE, Changed, NewSection, entries};
use crate::error::{Error, Result};
use crate::fetch::Http;
use crate::hooks::{self, Event, HookEvent, Ran};
use crate::model::Section;
use crate::model::bib::{PubKind, field};
use crate::model::custom::{Form, Layout};
use crate::model::section::is_semester;
use crate::model::teaching::Offering;
use crate::pubs::{self, Outcome};
use crate::query::{self, Filter};
use crate::render::Format;
use crate::store::Store;
use crate::style::StyleOverride;
use crate::{check, export, render};

/// The most of a hook's stdout or stderr a result carries.
const MAX_OUTPUT: usize = 8 * 1024;

/// What the tools work on.
pub struct Context<'a> {
    /// The data folder.
    pub store: &'a Store,
    /// The web, for DOIs and OpenAlex.
    pub http: &'a dyn Http,
    /// Whether to fire hooks after a change (not inside a hook).
    pub hooks: bool,
}

impl Context<'_> {
    /// The hooks for `event` (none when hooks are off), each run's output
    /// cut to [`MAX_OUTPUT`], and why none ran if `vitae.toml` cannot be
    /// read.
    fn fire(&self, event: &Event) -> (Vec<Ran>, Option<String>) {
        if !self.hooks {
            return (Vec::new(), None);
        }
        match hooks::fire(self.store, event) {
            Ok(runs) => (runs.into_iter().map(cut).collect(), None),
            Err(err) => (Vec::new(), Some(err.to_string())),
        }
    }

    /// `changed` and the hooks it fired, as JSON.
    fn done(&self, changed: &Changed) -> Value {
        let (hooks, hooks_error) = self.fire(&Event::change(changed));
        json!({"changed": changed, "hooks": hooks, "hooks_error": hooks_error})
    }
}

/// `ran` with its output cut to [`MAX_OUTPUT`] bytes each.
fn cut(mut ran: Ran) -> Ran {
    for text in [&mut ran.stdout, &mut ran.stderr] {
        if text.len() > MAX_OUTPUT {
            let end = (0..=MAX_OUTPUT)
                .rev()
                .find(|&i| text.is_char_boundary(i))
                .unwrap_or(0);
            text.truncate(end);
            text.push_str("\n[cut]\n");
        }
    }
    ran
}

/// `value` as JSON.
fn to_value<T: Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|err| Error::internal("a result as JSON", err))
}

/// `vitae check`: every problem, and how many entries there are.
#[must_use]
pub fn check(ctx: &Context<'_>) -> Value {
    let report = check::check(ctx.store, std::env::var_os("PATH").as_deref());
    let problems: Vec<String> = report.problems.iter().map(ToString::to_string).collect();
    json!({
        "ok": report.errors() == 0,
        "errors": report.errors(),
        "warnings": report.warnings(),
        "entries": report.entries,
        "problems": problems,
    })
}

/// Every section, with its entry count and, for a user-defined one, its
/// title.
///
/// # Errors
///
/// When the folder has errors (see `check`).
pub fn list_sections(ctx: &Context<'_>) -> Result<Value> {
    let sections = query::overview(&ctx.store.load()?.cv);
    Ok(json!({ "sections": sections }))
}

/// A section's name or alias.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SectionRequest {
    /// The section: a name (`presentations`), an alias (`talks`), a singular
    /// (`talk`), a user-defined section's name, or `semester`.
    pub section: String,
}

/// The JSON Schema of one entry in a section: its fields, which are
/// required, and what each means. Works on a folder with errors too, since
/// that is when the fields matter most.
///
/// # Errors
///
/// When the section is unknown.
pub fn describe_section(ctx: &Context<'_>, request: &SectionRequest) -> Result<Value> {
    if is_semester(&request.section) {
        return Ok(with_field(
            fields::schema::<Offering>(),
            COURSE,
            "The course's id.",
        ));
    }
    let cv = ctx.store.diagnose().cv;
    let section = Section::parse(&request.section, &cv)?;
    match section {
        Section::Publications => Ok(paper_schema()),
        Section::Service => {
            let help = "Where the role is held (an existing group, or a new one).";
            Ok(with_field(entries::schema(&section)?, entries::GROUP, help))
        }
        _ => entries::schema(&section),
    }
}

/// `schema` with a required text field `name` described by `help`.
fn with_field(mut schema: Value, name: &str, help: &str) -> Value {
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.insert(name.into(), json!({"type": "string", "description": help}));
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.push(Value::from(name));
    }
    schema
}

/// The fields a publication is written with, as a JSON Schema: BibTeX's own
/// names, vitae's, and the three it reads itself.
fn paper_schema() -> Value {
    let text = |help: &str| json!({"type": "string", "description": help});
    let kinds = format!("The kind: {}.", PubKind::names());
    json!({
        "type": "object",
        "description": "Any BibTeX field by name; these are the ones vitae reads.",
        "properties": {
            "kind": text(&kinds),
            "title": text("The title."),
            "author": text("Authors: `Family, Given and Family, Given`, or a list."),
            "date": text("When it was published (2026, 2026-03); written as year and month."),
            "key": text("The citation key; set on an entry, it renames it."),
            "booktitle": text("The proceedings or book."),
            "journal": text("The journal."),
            "pages": text("The page range."),
            "doi": text("The DOI."),
            field::VENUESHORT: text("The venue's short name (SIGCSE 2026)."),
            field::AWARD: text("An award (Best Paper)."),
            field::CVSHORT: text("true or false: force it into or out of the short CV."),
            field::CVVENUE: text("The venue as the CV shows it, when not the book or journal."),
            field::CVREVIEW: text("true while imported and not yet checked; remove it (null) once checked."),
            field::OPENALEX: text("The OpenAlex work id."),
        },
        "required": ["title", "author", "date"],
    })
}

/// Which entries to list.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QueryRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// Only entries dated in this year (2024, say) or later; ongoing ones are
    /// kept.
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
pub fn query(ctx: &Context<'_>, request: &QueryRequest) -> Result<Value> {
    let cv = ctx.store.load()?.cv;
    let section = Section::parse(&request.section, &cv)?;
    let filter = Filter {
        since: request.since,
        text: request.text.clone(),
    };
    Ok(json!({ "entries": query::query(&cv, &section, &filter) }))
}

/// One entry.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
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
/// When the folder has errors, the section is unknown, or there is no such
/// entry.
pub fn get_entry(ctx: &Context<'_>, request: &EntryRequest) -> Result<Value> {
    let cv = ctx.store.load()?.cv;
    let section = Section::parse(&request.section, &cv)?;
    let view = cv.views(&section).into_iter().find(|v| v.id == request.id);
    to_value(&view.ok_or_else(|| edit::not_found(&section, &request.id))?)
}

/// A new entry.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddRequest {
    /// The section (name, alias or singular), or `semester` to add a term to
    /// a course.
    pub section: String,
    /// The entry's fields by name (see `describe_section`). An `id` is made
    /// when none is given.
    pub fields: Fields,
}

/// Adds an entry, checks the folder, writes the section's file, and fires
/// the hooks.
///
/// # Errors
///
/// When a field is unknown, missing or bad, or the result fails the check.
pub fn add_entry(ctx: &Context<'_>, request: AddRequest) -> Result<Value> {
    let changed = edit::add(ctx.store, &request.section, request.fields)?;
    Ok(ctx.done(&changed))
}

/// Changes to an entry.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// Fields to set; `null` removes a field. Setting a service role's
    /// `group` moves it; setting a publication's `key` renames it.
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
/// When there is nothing to change, no such entry, or as [`add_entry`].
pub fn update_entry(ctx: &Context<'_>, request: UpdateRequest) -> Result<Value> {
    let pushes = request.push.into_iter().map(|(f, v)| Op::Push(f, v));
    let ops: Vec<Op> = Op::from_fields(request.set)
        .into_iter()
        .chain(pushes)
        .collect();
    let changed = edit::update(ctx.store, &request.section, &request.id, &ops)?;
    Ok(ctx.done(&changed))
}

/// An entry to end.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EndRequest {
    /// The section (name, alias or singular).
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// The end date (`2026`, `2026-05`, `Spring 2026`); the current year
    /// when left out.
    #[serde(default)]
    pub date: Option<String>,
}

/// Sets an entry's `end`, checks, writes and fires the hooks.
///
/// # Errors
///
/// When the date is bad, the section's entries have no end, or as
/// [`update_entry`].
pub fn end_entry(ctx: &Context<'_>, request: &EndRequest) -> Result<Value> {
    let date = request
        .date
        .as_deref()
        .map(Date::parse)
        .transpose()
        .map_err(Error::Usage)?;
    let changed = edit::end(ctx.store, &request.section, &request.id, date)?;
    Ok(ctx.done(&changed))
}

/// A new user-defined section.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateSectionRequest {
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
pub fn create_section(ctx: &Context<'_>, request: CreateSectionRequest) -> Result<Value> {
    let new = NewSection {
        name: request.name,
        title: request.title,
        layout: request.layout,
        forms: request.forms,
        after: request.after,
    };
    Ok(ctx.done(&edit::new_section(ctx.store, new)?))
}

/// A paper to add by DOI.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddPaperRequest {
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
pub fn add_paper_from_doi(ctx: &Context<'_>, request: AddPaperRequest) -> Result<Value> {
    let section = Section::Publications.name();
    let changed = edit::add_doi(ctx.store, ctx.http, section, &request.doi, request.fields)?;
    Ok(ctx.done(&changed))
}

/// What to import from OpenAlex.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    /// The OpenAlex author id (`A…`); the one in `profile.yml` when left out.
    #[serde(default)]
    pub openalex: Option<String>,
    /// Only works published in this year (2024, say) or later.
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
/// When there is no OpenAlex id, a requested work is not among the new
/// ones, OpenAlex fails, or an entry does not read.
pub fn pubs_import(ctx: &Context<'_>, request: &ImportRequest) -> Result<Value> {
    let options = pubs::Options {
        author: request.openalex.as_deref(),
        since: request.since,
        select: false,
        dry_run: request.dry_run,
        only: request.works.as_deref(),
    };
    match pubs::run(ctx.store, ctx.http, None, &options)? {
        Outcome::NothingNew(found) => Ok(json!({"found": found, "new": []})),
        Outcome::NonePicked(new) => Ok(json!({"new": new, "imported": []})),
        Outcome::Preview(works, bibtex) => Ok(json!({"new": works, "bibtex": bibtex})),
        Outcome::Imported(changed, _) => Ok(ctx.done(&changed)),
    }
}

/// What to render, and how.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    /// `long`, `short`, `resume`, or a template in the data folder's
    /// `templates/` (`render_options` lists them).
    pub template: String,
    /// What to produce: `pdf` (the default) or `tex` (no LaTeX needed).
    #[serde(default)]
    pub format: Format,
    /// The CV the template gets: `long`, `short` or `resume`. Left out, the
    /// template's own (`long` for the data folder's own templates).
    #[serde(default)]
    pub form: Option<Form>,
    /// This render's own style, over `[style]` in vitae.toml: `look`
    /// (`plain` or `fancy`), `palette` (which starts from its own colours),
    /// and any of the seven `colors` (six hex digits each). Choices other
    /// than vitae.toml's go into the file name.
    #[serde(default)]
    pub style: StyleOverride,
    /// Include phone, email and address from `private.yml`: a file of its
    /// own (`…-contact.pdf`), and no hooks fire for it.
    #[serde(default)]
    pub contact: bool,
}

/// Every choice `render` takes: templates, formats, forms, looks, palettes
/// with their colours, and the style vitae.toml sets now.
///
/// # Errors
///
/// When vitae.toml or `templates/` cannot be read.
pub fn render_options(ctx: &Context<'_>) -> Result<Value> {
    let settings = ctx.store.settings()?;
    to_value(&render::catalog::catalog(ctx.store, &settings.style)?)
}

/// Renders a CV to `<data>/out/` and returns the file written; fires the
/// render hooks unless it has contact details or is a trial (its own form
/// or style: see [`render::Options::fires_hooks`]).
///
/// # Errors
///
/// When the folder has errors, the template is unknown, contact details are
/// asked for with no `private.yml`, or LaTeX fails.
pub fn render(ctx: &Context<'_>, request: &RenderRequest) -> Result<Value> {
    let loaded = ctx.store.load()?;
    let options = render::Options {
        form: request.form,
        style: request.style.clone(),
        ..render::Options::new(&request.template, request.format, request.contact)
    };
    let written = render::render(ctx.store, &loaded, &options)?;
    let (hooks, hooks_error) = if options.fires_hooks() {
        ctx.fire(&Event::wrote(HookEvent::Render, &written))
    } else {
        (Vec::new(), None)
    };
    Ok(json!({"file": written, "hooks": hooks, "hooks_error": hooks_error}))
}

/// Where to export.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportRequest {
    /// Write the export to this `.json` file (relative to the data folder);
    /// only a missing file or an earlier vitae export is replaced. Returned
    /// instead when left out.
    #[serde(default)]
    pub to: Option<PathBuf>,
}

/// The public JSON snapshot: returned, or written to `to` (firing the
/// export hooks when the file changed).
///
/// # Errors
///
/// When the folder has errors, `to` is not a `.json` file or holds
/// something else, or it cannot be written.
pub fn export(ctx: &Context<'_>, request: &ExportRequest) -> Result<Value> {
    let Some(to) = &request.to else {
        let loaded = ctx.store.load()?;
        return to_value(&export::export(&loaded.cv, &loaded.settings));
    };
    let path = export_target(ctx.store, to)?;
    let changed = export::write_to(ctx.store, &path)?;
    let (hooks, hooks_error) = if changed {
        ctx.fire(&Event::wrote(HookEvent::Export, &path))
    } else {
        (Vec::new(), None)
    };
    Ok(json!({"file": path, "changed": changed, "hooks": hooks, "hooks_error": hooks_error}))
}

/// Where an export asked for at `to` may go: inside the data folder (a
/// relative path, never through `..`), a `.json` file, and either missing
/// or an earlier vitae export, so a tool call cannot write elsewhere or
/// replace an unrelated file.
fn export_target(store: &Store, to: &Path) -> Result<PathBuf> {
    let inside = to
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(Error::Usage(format!(
            "export: {} is outside the data folder; give a path inside it",
            to.display()
        )));
    }
    let path = store.dir().join(to);
    if path.extension().is_none_or(|ext| ext != "json") {
        return Err(Error::Usage(format!(
            "export: {} is not a .json file",
            path.display()
        )));
    }
    let existing = crate::fsutil::read_optional(&path)?;
    let ours = |text: &String| text.contains(r#""generator": "vitae "#);
    if existing.is_some_and(|text| !ours(&text)) {
        let message = format!(
            "export: {} holds something other than a vitae export",
            path.display()
        );
        return Err(Error::Usage(message));
    }
    Ok(std::path::absolute(&path).unwrap_or(path))
}

#[cfg(test)]
mod tests;

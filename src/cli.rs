//! Command-line interface: argument parsing, dispatch, and printing. No
//! logic lives here beyond choosing what to call and how to show it.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::config::{self, DIR_VAR};
use crate::date::Date;
use crate::edit::fields::{Fields, Op, parse_assignment};
use crate::edit::{self, Changed, NewSection};
use crate::fetch::{Http, Web, Work};
use crate::hooks::{self, Event, HookEvent, Ran};
use crate::model::custom::{Form, Layout};
use crate::model::{EntryView, Section};
use crate::problem::plural;
use crate::prompt::Ask;
use crate::pubs::Outcome;
use crate::query::{self, Filter, SectionSummary};
use crate::store::Store;
use crate::{check, export, init, prompt, pubs, render, schema};

/// Keep a CV as data; render it, export it, and serve it over MCP.
#[derive(Debug, Parser)]
#[command(version, long_about = None)]
pub struct Cli {
    /// The data folder. Overrides `$VITAE_DIR` and the config file.
    #[arg(long, global = true, value_name = "DIR")]
    pub data: Option<PathBuf>,

    /// Do not run the hooks configured in `vitae.toml` after a change.
    #[arg(long, global = true)]
    pub no_hooks: bool,

    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a data folder, empty or imported from a website's `data/`.
    Init(InitArgs),
    /// Check the data folder and list every problem.
    Check,
    /// Rewrite the YAML files in canonical form, writing missing ids.
    Fmt,
    /// List a section's entries, or every section with no section given.
    #[command(visible_alias = "query")]
    List(ListArgs),
    /// Print a data file's JSON Schema, or write them all to `.schema/`.
    Schema(SchemaArgs),
    /// Create or list user-defined sections.
    #[command(subcommand)]
    Section(SectionCommand),
    /// Add an entry: asks for its fields, or takes them all with --set.
    Add(AddArgs),
    /// Change an entry's fields.
    Edit(EditArgs),
    /// End an entry that has an end date (a position, a service role).
    End(EndArgs),
    /// Render a CV to PDF (or TeX) with a template: long, short, resume, or your own.
    Render(RenderArgs),
    /// Import publications from OpenAlex.
    #[command(subcommand)]
    Pubs(PubsCommand),
    /// Write the public JSON snapshot for a website (never `private.yml`).
    Export(ExportArgs),
    /// Run the hooks in `vitae.toml` by hand.
    #[command(subcommand)]
    Hooks(HooksCommand),
}

/// `vitae hooks …`.
#[derive(Debug, Subcommand)]
pub enum HooksCommand {
    /// Run the hooks for an event now, as if it had just happened.
    Run {
        /// The event: `change`, `render` or `export`.
        #[arg(long, default_value = "change", value_parser = parse_enum::<HookEvent>)]
        event: HookEvent,
    },
}

/// `vitae export`.
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Write the JSON to this file instead of printing it.
    #[arg(long, value_name = "PATH")]
    pub to: Option<PathBuf>,
}

/// `vitae pubs …`.
#[derive(Debug, Subcommand)]
pub enum PubsCommand {
    /// Import an author's works from OpenAlex into publications.bib, each
    /// marked `cvreview` until checked; works already there are skipped.
    Import(ImportArgs),
    /// Import every new work, asking nothing (for hooks and scripts).
    Sync,
}

/// `vitae pubs import`.
#[derive(Debug, Args)]
pub struct ImportArgs {
    /// The OpenAlex author id (default: `openalex` in profile.yml).
    #[arg(long, value_name = "ID")]
    pub openalex: Option<String>,
    /// Only works published in this year or later.
    #[arg(long, value_name = "YEAR")]
    pub since: Option<i32>,
    /// Pick the works to import from a list.
    #[arg(long)]
    pub select: bool,
    /// Print the BibTeX that would be added, and write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// `vitae add`.
#[derive(Debug, Args)]
pub struct AddArgs {
    /// The section (`talk`, `position`, `service`, `skills`, …), or
    /// `semester` to add a term to a course.
    pub section: String,
    /// A field, as `field=value`; repeat for more. A list is `[one, two]`.
    #[arg(long, value_name = "FIELD=VALUE", value_parser = parse_assignment)]
    pub set: Vec<(String, serde_json::Value)>,
    /// Ask nothing: fail when a required field is missing.
    #[arg(long)]
    pub no_prompt: bool,
    /// Add a paper by DOI: its BibTeX comes from doi.org (or Crossref).
    #[arg(long, value_name = "DOI")]
    pub doi: Option<String>,
}

/// `vitae edit`.
#[derive(Debug, Args)]
pub struct EditArgs {
    /// The section.
    pub section: String,
    /// The entry's id (see `vitae list <section>`).
    pub id: String,
    /// Set a field, as `field=value`.
    #[arg(long, value_name = "FIELD=VALUE", value_parser = parse_assignment)]
    pub set: Vec<(String, serde_json::Value)>,
    /// Remove a field.
    #[arg(long, value_name = "FIELD")]
    pub unset: Vec<String>,
    /// Append to a list field (`bullets`, `notes`, `offerings`, …), as
    /// `field=value`.
    #[arg(long, value_name = "FIELD=VALUE", value_parser = parse_assignment)]
    pub push: Vec<(String, serde_json::Value)>,
}

/// `vitae end`.
#[derive(Debug, Args)]
pub struct EndArgs {
    /// The section.
    pub section: String,
    /// The entry's id.
    pub id: String,
    /// The end date (default: this year).
    #[arg(long, value_parser = Date::parse)]
    pub date: Option<Date>,
}

/// `vitae render`.
#[derive(Debug, Args)]
pub struct RenderArgs {
    /// The template: `long`, `short`, `resume`, or one in `<data>/templates/`.
    pub template: String,
    /// Include phone, email and address from `private.yml`.
    #[arg(long)]
    pub contact: bool,
    /// Where to write the file (default `<data>/out/`).
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Write the `.tex` and stop.
    #[arg(long)]
    pub tex_only: bool,
}

/// `vitae init`.
#[derive(Debug, Args)]
pub struct InitArgs {
    /// Import this website `data/` folder (YAML files and publications.yml).
    #[arg(long, value_name = "DIR")]
    pub from: Option<PathBuf>,
    /// The name for an empty profile.
    #[arg(long)]
    pub name: Option<String>,
}

/// `vitae list` / `vitae query`.
#[derive(Debug, Args)]
pub struct ListArgs {
    /// The section (`talks`, `publications`, a user-defined one, …).
    pub section: Option<String>,
    /// Only entries dated in this year or later (ongoing ones are kept).
    #[arg(long, value_name = "YEAR", requires = "section")]
    pub since: Option<i32>,
    /// Only entries containing this text, in any field.
    #[arg(long, value_name = "TEXT", requires = "section")]
    pub text: Option<String>,
    /// Print JSON, for scripts.
    #[arg(long)]
    pub json: bool,
}

/// `vitae schema`.
#[derive(Debug, Args)]
pub struct SchemaArgs {
    /// The schema (`profile`, `employment`, …, `section`, `vitae`, or
    /// `export` for `vitae export`'s JSON).
    #[arg(required_unless_present = "write")]
    pub name: Option<String>,
    /// Write every schema into the data folder's `.schema/`.
    #[arg(long, conflicts_with = "name")]
    pub write: bool,
}

/// `vitae section …`.
#[derive(Debug, Subcommand)]
pub enum SectionCommand {
    /// Create a user-defined section.
    New {
        /// The section's name, also its file name (`programming-skills`).
        name: String,
        /// The heading (`Programming Skills`).
        #[arg(long)]
        title: String,
        /// `categories`, `list` or `dated`.
        #[arg(long, value_parser = parse_enum::<Layout>)]
        layout: Layout,
        /// Which CVs show it: `long`, `short`, `resume` (comma-separated).
        #[arg(long, value_delimiter = ',', value_parser = parse_enum::<Form>)]
        forms: Vec<Form>,
        /// The section it follows in the CV.
        #[arg(long)]
        after: Option<String>,
    },
    /// List user-defined sections.
    List,
}

/// Parses a lowercase serde enum name from the command line.
fn parse_enum<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|err| err.to_string())
}

/// What a command can reach beyond its arguments: the web, and someone to
/// ask questions (`None` when not at a terminal, so nothing ever waits on
/// an answer that cannot come).
pub struct Context<'a, 'b> {
    /// Makes web requests.
    pub http: &'a dyn Http,
    /// Asks questions.
    pub ask: Option<&'a mut dyn Ask>,
    /// Where hooks' output and warnings go (stderr, never the output).
    pub log: &'b mut dyn Write,
}

/// Runs the command the user asked for, printing to `out`. Questions are
/// asked at the terminal when stdin and stderr are one.
///
/// # Errors
///
/// Returns an error when the command fails; the binary prints it and exits
/// non-zero.
pub fn run(cli: &Cli, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let mut terminal = prompt::Terminal;
    let at_terminal = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    let ask: Option<&mut dyn Ask> = if at_terminal {
        Some(&mut terminal)
    } else {
        None
    };
    let http = Web::default();
    let mut log = std::io::stderr().lock();
    let log: &mut dyn Write = &mut log;
    run_with(
        cli,
        out,
        Context {
            http: &http,
            ask,
            log,
        },
    )
}

/// [`run`], reaching the web and asking questions through `context`.
///
/// # Errors
///
/// As [`run`].
pub fn run_with(
    cli: &Cli,
    out: &mut dyn Write,
    context: Context<'_, '_>,
) -> anyhow::Result<ExitCode> {
    let dir = config::data_dir(cli.data.as_deref(), std::env::var_os(DIR_VAR).as_deref())?;
    let store = Store::new(dir);
    let Context { http, ask, log } = context;
    let event = match &cli.command {
        Command::Init(args) => return run_init(&store, args, out),
        Command::Check => return run_check(&store, out),
        Command::List(args) => return run_list(&store, args, out),
        Command::Schema(args) => return run_schema(&store, args, out),
        Command::Hooks(HooksCommand::Run { event }) => return run_hooks(&store, *event, out, log),
        Command::Fmt => run_fmt(&store, out)?,
        Command::Section(command) => run_section(&store, command, out)?,
        Command::Add(args) => run_add(&store, args, http, ask, out)?,
        Command::Edit(args) => run_edit(&store, args, out)?,
        Command::End(args) => run_end(&store, args, out)?,
        Command::Render(args) => run_render(&store, args, out)?,
        Command::Pubs(command) => run_pubs(&store, command, http, ask, out)?,
        Command::Export(args) => run_export(&store, args, out)?,
    };
    if let Some(event) = event.filter(|_| !cli.no_hooks) {
        report(&hooks::fire(&store, &event), log)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// What a command that changes or writes something returns: the event its
/// hooks fire on, if it did anything.
type Fired = anyhow::Result<Option<Event>>;

/// `vitae hooks run`: the hooks for `event`, run now.
fn run_hooks(
    store: &Store,
    event: HookEvent,
    out: &mut dyn Write,
    log: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    let runs = hooks::fire(store, &Event::new(event));
    if runs.is_empty() {
        writeln!(out, "No hooks run on `{}`", event.name())?;
    }
    report(&runs, log)?;
    let failed = runs.iter().any(|r| !r.succeeded());
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Shows each hook's output, and a warning for one that did not succeed.
fn report(runs: &[Ran], log: &mut dyn Write) -> std::io::Result<()> {
    for ran in runs {
        log.write_all(ran.stdout.as_bytes())?;
        log.write_all(ran.stderr.as_bytes())?;
        if !ran.succeeded() {
            writeln!(log, "warning: {ran}")?;
        }
    }
    Ok(())
}

/// `vitae export`.
fn run_export(store: &Store, args: &ExportArgs, out: &mut dyn Write) -> Fired {
    let Some(path) = &args.to else {
        write!(out, "{}", export::snapshot(store)?)?;
        return Ok(Some(Event::new(HookEvent::Export)));
    };
    export::write_to(store, path)?;
    writeln!(out, "Wrote {}", path.display())?;
    Ok(Some(Event::wrote(HookEvent::Export, path)))
}

/// `vitae pubs …`.
fn run_pubs(
    store: &Store,
    command: &PubsCommand,
    http: &dyn Http,
    ask: Option<&mut dyn Ask>,
    out: &mut dyn Write,
) -> Fired {
    let options = match command {
        PubsCommand::Import(args) => pubs::Options {
            author: args.openalex.as_deref(),
            since: args.since,
            select: args.select,
            dry_run: args.dry_run,
        },
        PubsCommand::Sync => pubs::Options::default(),
    };
    match pubs::run(store, http, ask, &options)? {
        Outcome::NothingNew(found) => {
            let found = plural(found, "work");
            writeln!(
                out,
                "Nothing new: {found} on OpenAlex, all in publications.bib"
            )?;
        }
        Outcome::NonePicked(new) => writeln!(out, "Nothing imported: none of {new} picked")?,
        Outcome::Preview(text) => write!(out, "{text}")?,
        Outcome::Imported(changed, works) => {
            print_imported(&changed, &works, out)?;
            return Ok(Some(Event::change(&changed)));
        }
    }
    Ok(None)
}

/// One line per imported work, then how many are left to review.
fn print_imported(changed: &Changed, works: &[Work], out: &mut dyn Write) -> std::io::Result<()> {
    for (key, work) in changed.ids.iter().zip(works) {
        writeln!(out, "Added {key}: {}", pubs::label(work))?;
    }
    let count = plural(works.len(), "entry");
    writeln!(
        out,
        "{count} to review: remove `cvreview` from each once checked"
    )
}

/// `vitae add`: asks for missing fields when there is someone to ask.
fn run_add(
    store: &Store,
    args: &AddArgs,
    http: &dyn Http,
    ask: Option<&mut dyn Ask>,
    out: &mut dyn Write,
) -> Fired {
    let mut fields: Fields = args.set.iter().cloned().collect();
    let ask = ask.filter(|_| !args.no_prompt);
    if let Some(doi) = &args.doi {
        if let Some(ask) = ask.filter(|_| fields.is_empty()) {
            prompt::ask_paper_extras(ask, &mut fields)?;
        }
        let changed = edit::add_doi(store, http, &args.section, doi, fields)?;
        return print_changed(("Added", "to"), &changed, out);
    }
    if let Some(ask) = ask {
        let cv = store.load()?.cv;
        let required_only = !fields.is_empty();
        prompt::ask_entry(ask, &cv, &args.section, &mut fields, required_only)?;
    }
    print_changed(
        ("Added", "to"),
        &edit::add(store, &args.section, fields)?,
        out,
    )
}

/// `vitae edit`.
fn run_edit(store: &Store, args: &EditArgs, out: &mut dyn Write) -> Fired {
    let sets = args.set.iter().map(|(f, v)| Op::Set(f.clone(), v.clone()));
    let unsets = args.unset.iter().map(|f| Op::Unset(f.clone()));
    let pushes = args
        .push
        .iter()
        .map(|(f, v)| Op::Push(f.clone(), v.clone()));
    let ops: Vec<Op> = sets.chain(unsets).chain(pushes).collect();
    if ops.is_empty() {
        anyhow::bail!("nothing to change: give --set, --unset or --push");
    }
    let changed = edit::update(store, &args.section, &args.id, &ops)?;
    print_changed(("Changed", "in"), &changed, out)
}

/// `vitae end`.
fn run_end(store: &Store, args: &EndArgs, out: &mut dyn Write) -> Fired {
    let date = args.date.unwrap_or_else(|| Date::Year(this_year()));
    let changed = edit::end(store, &args.section, &args.id, date)?;
    print_changed(("Ended", "in"), &changed, out)
}

/// The current year, from the local clock.
fn this_year() -> i32 {
    chrono::Datelike::year(&chrono::Local::now())
}

/// One line saying what a change did, from a verb and a preposition:
/// `Added data-2025 to presentations.yml`.
fn print_changed((verb, place): (&str, &str), changed: &Changed, out: &mut dyn Write) -> Fired {
    let (ids, files) = (changed.ids.join(", "), changed.files.join(", "));
    writeln!(out, "{verb} {ids} {place} {files}")?;
    Ok(Some(Event::change(changed)))
}

/// `vitae init`.
fn run_init(store: &Store, args: &InitArgs, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let cv = init::init(store, args.from.as_deref(), args.name.as_deref())?;
    writeln!(out, "Created {}", store.dir().display())?;
    print_overview(&query::overview(&cv), out)?;
    Ok(ExitCode::SUCCESS)
}

/// `vitae check`: every problem, then a one-line verdict.
fn run_check(store: &Store, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let report = check::check(store, std::env::var_os("PATH").as_deref());
    for problem in &report.problems {
        writeln!(out, "{problem}")?;
    }
    let warnings = plural(report.warnings(), "warning");
    if report.errors() > 0 {
        writeln!(out, "{}, {warnings}", plural(report.errors(), "error"))?;
        return Ok(ExitCode::FAILURE);
    }
    writeln!(out, "ok: {}, {warnings}", plural(report.entries, "entry"))?;
    Ok(ExitCode::SUCCESS)
}

/// `vitae render`.
fn run_render(store: &Store, args: &RenderArgs, out: &mut dyn Write) -> Fired {
    let loaded = store.load()?;
    let options = render::Options {
        template: args.template.clone(),
        contact: args.contact,
        out_dir: args.out.clone(),
        tex_only: args.tex_only,
        year: this_year(),
    };
    let written = render::render(store, &loaded, &options)?;
    writeln!(out, "Wrote {}", written.display())?;
    Ok(Some(Event::wrote(HookEvent::Render, &written)))
}

/// `vitae fmt`.
fn run_fmt(store: &Store, out: &mut dyn Write) -> Fired {
    let changed = edit::format(store)?;
    if changed.is_empty() {
        writeln!(out, "Nothing to change")?;
        return Ok(None);
    }
    for file in changed {
        writeln!(out, "Rewrote {file}")?;
    }
    Ok(Some(Event::new(HookEvent::Change)))
}

/// `vitae list` / `vitae query`.
fn run_list(store: &Store, args: &ListArgs, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let loaded = store.load()?;
    let Some(name) = &args.section else {
        let overview = query::overview(&loaded.cv);
        return print(args.json, &overview, out, |o, out| print_overview(o, out))
            .map(|()| ExitCode::SUCCESS);
    };
    let section = Section::parse(name, &loaded.cv)?;
    let filter = Filter {
        since: args.since,
        text: args.text.clone(),
    };
    let views = query::query(&loaded.cv, &section, &filter);
    print(args.json, &views, out, |views, out| print_views(views, out))?;
    Ok(ExitCode::SUCCESS)
}

/// `vitae schema`.
fn run_schema(store: &Store, args: &SchemaArgs, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    if let Some(name) = &args.name {
        write!(out, "{}", schema::json(name)?)?;
    } else {
        store.write_schemas(&store.lock()?)?;
        writeln!(out, "Wrote {}", store.path(schema::DIR).display())?;
    }
    Ok(ExitCode::SUCCESS)
}

/// `vitae section …`.
fn run_section(store: &Store, command: &SectionCommand, out: &mut dyn Write) -> Fired {
    match command {
        SectionCommand::New {
            name,
            title,
            layout,
            forms,
            after,
        } => {
            let new = NewSection {
                name: name.clone(),
                title: title.clone(),
                layout: *layout,
                forms: forms.clone(),
                after: after.clone(),
            };
            let changed = edit::new_section(store, new)?;
            writeln!(out, "Created {}", changed.files.join(", "))?;
            return Ok(Some(Event::change(&changed)));
        }
        SectionCommand::List => {
            let loaded = store.load()?;
            let custom: Vec<_> = query::overview(&loaded.cv)
                .into_iter()
                .filter(|s| !Section::is_reserved(&s.section))
                .collect();
            print_overview(&custom, out)?;
        }
    }
    Ok(None)
}

/// Prints `value` as JSON when `json`, else with `human`.
fn print<T: Serialize + ?Sized>(
    json: bool,
    value: &T,
    out: &mut dyn Write,
    human: impl FnOnce(&T, &mut dyn Write) -> std::io::Result<()>,
) -> anyhow::Result<()> {
    if json {
        serde_json::to_writer_pretty(&mut *out, value)?;
        writeln!(out)?;
    } else {
        human(value, out)?;
    }
    Ok(())
}

/// One line per section: name, entry count, and a user section's title.
fn print_overview(sections: &[SectionSummary], out: &mut dyn Write) -> std::io::Result<()> {
    let width = sections.iter().map(|s| s.section.len()).max().unwrap_or(0);
    for summary in sections {
        let title = summary
            .title
            .as_ref()
            .map_or_default(|t| format!("  ({t})"));
        writeln!(
            out,
            "{:<width$}  {:>4}{title}",
            summary.section, summary.entries
        )?;
    }
    Ok(())
}

/// One line per entry: id, date, summary, in aligned columns.
fn print_views(views: &[EntryView], out: &mut dyn Write) -> std::io::Result<()> {
    let dates: Vec<String> = views
        .iter()
        .map(|v| v.date.map_or_default(|d| d.to_string()))
        .collect();
    let id_width = views.iter().map(|v| v.id.len()).max().unwrap_or(0);
    let date_width = dates.iter().map(|d| d.chars().count()).max().unwrap_or(0);
    for (view, date) in views.iter().zip(&dates) {
        writeln!(
            out,
            "{:<id_width$}  {date:<date_width$}  {}",
            view.id, view.summary
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

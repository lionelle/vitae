//! Command-line interface: argument parsing, dispatch, and printing. No
//! logic lives here beyond choosing what to call and how to show it.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::config::{self, DIR_VAR};
use crate::edit::{self, NewSection};
use crate::model::custom::{Form, Layout};
use crate::model::{EntryView, Section};
use crate::problem::Problem;
use crate::query::{self, Filter, SectionSummary};
use crate::store::Store;
use crate::{init, render, schema, tools};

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
    /// Render a CV to PDF (or TeX) with a template: long, short, resume, or your own.
    Render(RenderArgs),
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
    /// Only entries dated in this year or later.
    #[arg(long, value_name = "YEAR")]
    pub since: Option<i32>,
    /// Only entries containing this text, in any field.
    #[arg(long, value_name = "TEXT")]
    pub text: Option<String>,
    /// Print JSON, for scripts.
    #[arg(long)]
    pub json: bool,
}

/// `vitae schema`.
#[derive(Debug, Args)]
pub struct SchemaArgs {
    /// The schema (`profile`, `employment`, …, `section`, `vitae`).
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
        /// Which CVs show it: `long`, `short` (comma-separated).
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

/// Runs the command the user asked for, printing to `out`.
///
/// # Errors
///
/// Returns an error when the command fails; the binary prints it and exits
/// non-zero.
pub fn run(cli: &Cli, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let dir = config::data_dir(cli.data.as_deref(), std::env::var_os(DIR_VAR).as_deref())?;
    let store = Store::new(dir);
    match &cli.command {
        Command::Init(args) => run_init(&store, args, out),
        Command::Check => run_check(&store, out),
        Command::Fmt => run_fmt(&store, out),
        Command::List(args) => run_list(&store, args, out),
        Command::Schema(args) => run_schema(&store, args, out),
        Command::Section(command) => run_section(&store, command, out),
        Command::Render(args) => run_render(&store, args, out),
    }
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
    let loaded = store.diagnose();
    let mut problems = loaded.problems;
    let path = std::env::var_os("PATH");
    for tool in tools::missing(&tools::RENDER_TOOLS, path.as_deref()) {
        problems.push(Problem::warning(
            tool,
            "is not installed; `vitae render` needs it",
        ));
    }
    for problem in &problems {
        writeln!(out, "{problem}")?;
    }
    let errors = problems.iter().filter(|p| p.is_error()).count();
    let warnings = plural(problems.len() - errors, "warning");
    if errors > 0 {
        writeln!(out, "{}, {warnings}", plural(errors, "error"))?;
        return Ok(ExitCode::FAILURE);
    }
    let entries: usize = query::overview(&loaded.cv).iter().map(|s| s.entries).sum();
    writeln!(out, "ok: {}, {warnings}", plural(entries, "entry"))?;
    Ok(ExitCode::SUCCESS)
}

/// `vitae render`.
fn run_render(store: &Store, args: &RenderArgs, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let loaded = store.load()?;
    let options = render::Options {
        template: args.template.clone(),
        contact: args.contact,
        out_dir: args.out.clone(),
        tex_only: args.tex_only,
        year: chrono::Datelike::year(&chrono::Local::now()),
    };
    let written = render::render(store, &loaded, &options)?;
    writeln!(out, "Wrote {}", written.display())?;
    Ok(ExitCode::SUCCESS)
}

/// `vitae fmt`.
fn run_fmt(store: &Store, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let changed = edit::format(store)?;
    if changed.is_empty() {
        writeln!(out, "Nothing to change")?;
    }
    for file in changed {
        writeln!(out, "Rewrote {file}")?;
    }
    Ok(ExitCode::SUCCESS)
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
        store.write_schemas()?;
        writeln!(out, "Wrote {}", store.path(schema::DIR).display())?;
    }
    Ok(ExitCode::SUCCESS)
}

/// `vitae section …`.
fn run_section(
    store: &Store,
    command: &SectionCommand,
    out: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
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
            writeln!(out, "Created {}", edit::new_section(store, new)?)?;
        }
        SectionCommand::List => {
            let loaded = store.load()?;
            let custom: Vec<_> = query::overview(&loaded.cv)
                .into_iter()
                .filter(|s| s.title.is_some())
                .collect();
            print_overview(&custom, out)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `count` and `noun`, plural when `count` is not one (`entry` → `entries`).
fn plural(count: usize, noun: &str) -> String {
    match (count, noun.strip_suffix('y')) {
        (1, _) => format!("1 {noun}"),
        (_, Some(stem)) => format!("{count} {stem}ies"),
        (_, None) => format!("{count} {noun}s"),
    }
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

/// One line per entry: id, date, summary.
fn print_views(views: &[EntryView], out: &mut dyn Write) -> std::io::Result<()> {
    let width = views.iter().map(|v| v.id.len()).max().unwrap_or(0);
    for view in views {
        let date = view.date.map_or_default(|d| d.to_string());
        writeln!(out, "{:<width$}  {date:<11}  {}", view.id, view.summary)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

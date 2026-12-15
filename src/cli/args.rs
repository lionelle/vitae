//! The command line's shape: clap's definitions of every command and its
//! arguments. What each command does is in the parent module.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use serde::de::DeserializeOwned;

use crate::date::Date;
use crate::edit::fields::{parse_assignment, split_pair};
use crate::hooks::HookEvent;
use crate::model::custom::{Form, Layout};
use crate::render::Format;
use crate::style::{Look, Palette};

/// Keep a CV as data; render it, export it, and serve it over MCP.
#[derive(Debug, Parser)]
#[command(version, long_about = None)]
pub struct Cli {
    /// The data folder. Overrides `$VITAE_DIR` and the config file.
    #[arg(long, global = true, value_name = "DIR")]
    pub data: Option<PathBuf>,

    /// Do not run the hooks configured in `vitae.toml` after a change, a
    /// render, an export or a site build.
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
    /// List a section's entries; with no section, each section's count, or
    /// with a filter every section's entries that pass it.
    ///
    /// A period keeps what falls in it: a talk or a paper by its date, a
    /// position or a role while it ran (an ongoing one from its start on), a
    /// course by the terms taught in it. A year or a month counts in any
    /// period it reaches into. Undated entries are left out, but for one
    /// still going (a project with no start) in a period with no end.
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
    /// End an entry that has an end date (a position, a service role, a project, a user-defined section's entry).
    End(EndArgs),
    /// Render a CV with a template (long, short, resume, or your own), as PDF, TeX, a web page or Markdown, in any style (Markdown has none).
    ///
    /// Choices that differ from the usual (a form other than the template's
    /// own, a period, some sections, a style over vitae.toml's) go into the
    /// file name, so a render never replaces one made with other choices;
    /// such a trial fires no render hooks.
    ///
    /// A period keeps what falls in it: a talk or a paper by its date, a
    /// position or a role while it ran, a course with only the terms taught
    /// in it; undated entries are left out (but one still going, such as a
    /// project with no start, in a period with no end), and the period heads
    /// the CV.
    Render(RenderArgs),
    /// Import publications from OpenAlex.
    #[command(subcommand)]
    Pubs(PubsCommand),
    /// Write the public JSON snapshot for a website (never `private.yml`).
    Export(ExportArgs),
    /// Build a website from the data folder (pages, PDFs, your own pages in site/).
    #[command(subcommand)]
    Site(SiteCommand),
    /// Run the hooks in `vitae.toml` by hand.
    #[command(subcommand)]
    Hooks(HooksCommand),
    /// Serve the CV over MCP on stdin/stdout, for an assistant
    /// (`claude mcp add vitae -- vitae mcp`).
    #[cfg(feature = "mcp")]
    Mcp,
}

/// `vitae hooks …`.
#[derive(Debug, Subcommand)]
pub enum HooksCommand {
    /// Run the hooks for an event now, as if it had just happened.
    Run {
        /// The event: `change`, `render`, `export` or `site`.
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

/// `vitae site …`.
#[derive(Debug, Subcommand)]
pub enum SiteCommand {
    /// Start a website: the home page's introduction (site/pages/index.md),
    /// site/static/ and site/templates/, and `[site]` in vitae.toml; never
    /// replaces a file.
    Init,
    /// Build the website into `[site] out` (default `out/site`): the
    /// built-in pages, the pages in site/pages/, site/static/, and the PDFs.
    Build(SiteBuildArgs),
    /// Preview the site while you edit: build it into out/site-preview,
    /// serve it on 127.0.0.1, and build again (reloading the page) whenever
    /// a file of the data folder changes. Ctrl-C stops it.
    Serve(SiteServeArgs),
    /// Add a GitHub Actions workflow, .github/workflows/vitae-site.yml,
    /// that builds the site and publishes it with GitHub Pages on every push
    /// to a branch (the data folder is the repository's root). Running it
    /// again updates it; a workflow of your own is never replaced.
    Workflow(SiteWorkflowArgs),
}

/// `vitae site workflow`.
#[derive(Debug, Args)]
pub struct SiteWorkflowArgs {
    /// The branch whose pushes publish the site (by default the one the
    /// folder's repository is on, else main).
    #[arg(long)]
    pub branch: Option<String>,
}

/// `vitae site serve`.
#[derive(Debug, Args)]
pub struct SiteServeArgs {
    /// The port, on 127.0.0.1 (0 for any free one).
    #[arg(long, default_value_t = crate::site::serve::PORT)]
    pub port: u16,
    /// Build the PDFs too (LaTeX makes each build slower).
    #[arg(long)]
    pub pdf: bool,
}

/// `vitae site build`.
#[derive(Debug, Args)]
pub struct SiteBuildArgs {
    /// Build into this folder instead of `[site] out`.
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Leave the PDFs out (no LaTeX needed).
    #[arg(long)]
    pub no_pdf: bool,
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
    /// The entry's id: a paper's or talk's citation key (see
    /// `vitae list <section>`).
    pub id: String,
    /// Set a field, as `field=value` (papers and talks by BibTeX name:
    /// `eventtitle`, not `event`).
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
    #[arg(required_unless_present = "list")]
    pub template: Option<String>,
    /// List the templates, formats, forms, looks and palettes, and stop.
    #[arg(long, conflicts_with_all = [
        "template", "format", "tex_only", "form", "look", "palette", "colors", "contact", "out",
        "sections", "year", "from", "to",
    ])]
    pub list: bool,
    /// What to write: `pdf` (the default), `tex`, `html` or `md` (Markdown;
    /// `markdown` works too).
    #[arg(long, value_parser = parse_enum::<Format>)]
    pub format: Option<Format>,
    /// Write the `.tex` and stop: the same as `--format tex`.
    #[arg(long, conflicts_with = "format")]
    pub tex_only: bool,
    /// The CV the template gets: `long`, `short` or `resume` (default: the
    /// template's own; `long` for one of yours).
    #[arg(long, value_parser = parse_enum::<Form>)]
    pub form: Option<Form>,
    /// The look for this render: `plain` or `fancy` (default: `vitae.toml`'s).
    #[arg(long, value_parser = parse_enum::<Look>)]
    pub look: Option<Look>,
    /// The palette for this render, with its own colours: ink, harbor,
    /// forest, plum, ember or crimson (default: `vitae.toml`'s).
    #[arg(long, value_parser = parse_enum::<Palette>)]
    pub palette: Option<Palette>,
    /// A colour for this render, over the rest: `NAME=HEX`, with a name from
    /// `[style.colors]` (`accent=B22234`; `--list` names them). Repeat it
    /// for more.
    #[arg(long = "color", value_name = "NAME=HEX", value_parser = parse_pair)]
    pub colors: Vec<(String, String)>,
    /// Include phone, email and address from `private.yml`.
    #[arg(long)]
    pub contact: bool,
    /// Where to write the file (default `<data>/out/`).
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Only these sections, in the CV's order, even ones the CV leaves out
    /// (but none the form never shows: the résumé has only employment,
    /// education and user-defined sections, and the short CV no advising,
    /// grants or certifications): `--section talks,service`. Repeat it, or
    /// separate names with commas.
    #[arg(long = "section", value_name = "SECTION", value_delimiter = ',')]
    pub sections: Vec<String>,
    /// Which time to keep (last, as its own heading in the help).
    #[command(flatten, next_help_heading = "Period")]
    pub period: PeriodArgs,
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
    /// Also add the GitHub Pages workflow (`vitae site workflow`), without
    /// asking; at a terminal, init asks.
    #[arg(long)]
    pub workflow: bool,
}

/// `vitae list` / `vitae query`.
#[derive(Debug, Args)]
pub struct ListArgs {
    /// The section (`talks`, `publications`, a user-defined one, …). Left
    /// out with a filter, every section's entries that pass it.
    pub section: Option<String>,
    /// Only entries containing this text, in any field.
    #[arg(long, value_name = "TEXT")]
    pub text: Option<String>,
    /// Print JSON, for scripts.
    #[arg(long)]
    pub json: bool,
    /// Which time to keep entries from (last, as its own heading in the
    /// help).
    #[command(flatten, next_help_heading = "Period")]
    pub period: PeriodArgs,
}

/// A period to keep entries from: a year, or a range open at either end
/// (the commands that take it say what it keeps).
#[derive(Debug, Args)]
pub struct PeriodArgs {
    /// Only what falls in this year.
    #[arg(long, value_name = "YEAR", conflicts_with_all = ["from", "to"])]
    pub year: Option<i32>,
    /// Only what falls on or after this date: `2024`, `2025-07`, `Fall
    /// 2025`.
    #[arg(long, visible_alias = "since", value_name = "DATE", value_parser = Date::parse)]
    pub from: Option<Date>,
    /// Only what falls on or before this date (to its last day: `--to 2026-06`
    /// takes all of June).
    #[arg(long, value_name = "DATE", value_parser = Date::parse)]
    pub to: Option<Date>,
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

/// `NAME=VALUE` split at its first `=`, each trimmed.
pub(crate) fn parse_pair(text: &str) -> Result<(String, String), String> {
    split_pair(text).map(|(name, value)| (name.to_owned(), value.trim().to_owned()))
}

/// Parses a lowercase serde enum name from the command line.
pub(crate) fn parse_enum<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(text.to_owned()))
        .map_err(|err| err.to_string())
}

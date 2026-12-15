//! Command-line interface: argument parsing, dispatch, printing, and firing
//! the hooks a command's `Event` names. No logic lives here beyond choosing
//! what to call and how to show it.

mod args;

use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use serde::Serialize;

pub use args::*;

use crate::config::{self, DIR_VAR};
use crate::date::Period;

use crate::edit::fields::{Fields, Op};
use crate::edit::{self, Changed, NewSection};
use crate::error::Error;
use crate::fetch::{Http, Web, Work};
use crate::hooks::{self, Event, HookEvent, Ran};
use crate::model::{EntryView, Section};
use crate::problem::plural;
use crate::prompt::Ask;
use crate::pubs::Outcome;
use crate::query::{self, Filter, SectionSummary};
use crate::render::catalog::{Catalog, Origin, catalog};
use crate::render::{Format, Language};
use crate::store::Store;
use crate::style::{ColorChoices, Colors, StyleOverride};
use crate::{check, export, init, prompt, pubs, render, schema, site};

/// What a command can reach beyond its arguments.
pub struct Context<'a, 'b> {
    /// Makes web requests.
    pub http: &'a dyn Http,
    /// Asks questions: `None` when not at a terminal, so nothing ever waits
    /// on an answer that cannot come.
    pub ask: Option<&'a mut dyn Ask>,
    /// Where hooks' output and warnings go: stderr, never the output.
    pub log: &'b mut dyn Write,
    /// Whether this runs inside a hook, where no hooks fire.
    pub in_hook: bool,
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
    let mut log = std::io::stderr();
    let in_hook = hooks::inside_a_hook();
    run_with(
        cli,
        out,
        Context {
            http: &http,
            ask,
            log: &mut log,
            in_hook,
        },
    )
}

/// [`run`], reaching the web, asking questions and reporting hooks through
/// `context`. A command that changes or writes something then fires the
/// hooks for it (unless `--no-hooks` or inside a hook); their output and
/// any failure go to `context.log`, and do not fail the command.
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
    let Context {
        http,
        ask,
        log,
        in_hook,
    } = context;
    let hooks_on = !cli.no_hooks && !in_hook;
    let event = match &cli.command {
        Command::Init(args) => return run_init(&store, args, ask, out),
        Command::Check => return run_check(&store, out),
        Command::List(args) => return run_list(&store, args, out),
        Command::Schema(args) => return run_schema(&store, args, out),
        Command::Hooks(HooksCommand::Run { event }) => {
            return run_hooks(&store, *event, hooks_on, out, log);
        }
        Command::Site(SiteCommand::Serve(args)) => return run_site_serve(&store, args, out),
        #[cfg(feature = "mcp")]
        Command::Mcp => {
            crate::mcp::run(store, hooks_on)?;
            return Ok(ExitCode::SUCCESS);
        }
        command => run_changing(&store, command, http, ask, out)?,
    };
    if let Some(event) = event.filter(|_| hooks_on) {
        fire(&store, &event, log);
    }
    Ok(ExitCode::SUCCESS)
}

/// Runs a command that may change or write something, and returns the
/// event its hooks fire on. (The others are dispatched in [`run_with`].)
fn run_changing(
    store: &Store,
    command: &Command,
    http: &dyn Http,
    ask: Option<&mut dyn Ask>,
    out: &mut dyn Write,
) -> Fired {
    match command {
        Command::Fmt => run_fmt(store, out),
        Command::Section(command) => run_section(store, command, out),
        Command::Add(args) => run_add(store, args, http, ask, out),
        Command::Edit(args) => run_edit(store, args, out),
        Command::End(args) => run_end(store, args, out),
        Command::Render(args) => run_render(store, args, out),
        Command::Pubs(command) => run_pubs(store, command, http, ask, out),
        Command::Export(args) => run_export(store, args, out),
        Command::Site(SiteCommand::Build(args)) => run_site_build(store, args, out),
        Command::Site(SiteCommand::Init) => run_site_init(store, out),
        Command::Site(SiteCommand::Workflow(args)) => {
            run_site_workflow(store, args.branch.as_deref(), out)
        }
        Command::Init(_)
        | Command::Check
        | Command::List(_)
        | Command::Schema(_)
        | Command::Hooks(_)
        | Command::Site(SiteCommand::Serve(_)) => Ok(None),
        #[cfg(feature = "mcp")]
        Command::Mcp => Ok(None),
    }
}

/// Fires the hooks for `event` after a command, reporting to `log`. A
/// `vitae.toml` that cannot be read is a warning: the command's work is
/// done.
fn fire(store: &Store, event: &Event, log: &mut dyn Write) {
    match hooks::fire(store, event) {
        Ok(runs) => report(&runs, log),
        Err(err) => {
            let _ = writeln!(log, "warning: no hooks ran: {err}");
        }
    }
}

/// What a command that changes or writes something returns: the event its
/// hooks fire on, if it did anything.
type Fired = anyhow::Result<Option<Event>>;

/// `vitae hooks run`: the hooks for `event`, run now, when hooks are `on`
/// (not turned off with `--no-hooks`, and not inside a hook).
fn run_hooks(
    store: &Store,
    event: HookEvent,
    on: bool,
    out: &mut dyn Write,
    log: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    if !on {
        anyhow::bail!("hooks are off here (--no-hooks, or inside a hook)");
    }
    let runs = hooks::fire(store, &Event::new(event))?;
    if runs.is_empty() {
        writeln!(out, "No hooks run on `{}`", event.name())?;
    }
    report(&runs, log);
    let failed = runs.iter().filter(|r| !r.succeeded()).count();
    if failed > 0 {
        let message = format!("{failed} of {} failed", runs.len());
        return Err(Error::external("hooks", message).into());
    }
    Ok(ExitCode::SUCCESS)
}

/// Shows each hook's output, and a warning for one that did not succeed.
/// Writing to `log` may fail (stderr closed); the change already happened,
/// so that is not an error.
fn report(runs: &[Ran], log: &mut dyn Write) {
    for ran in runs {
        let _ = log.write_all(ran.stdout.as_bytes());
        let _ = log.write_all(ran.stderr.as_bytes());
        if !ran.succeeded() {
            let _ = writeln!(log, "warning: {ran}");
        }
    }
}

/// `vitae export`.
/// Export hooks fire only when a file changed: printing the export is a
/// preview, and an unchanged file has nothing new to publish.
fn run_export(store: &Store, args: &ExportArgs, out: &mut dyn Write) -> Fired {
    let Some(path) = &args.to else {
        write!(out, "{}", export::snapshot(store)?)?;
        return Ok(None);
    };
    if !export::write_to(store, path)? {
        writeln!(out, "Unchanged {}", path.display())?;
        return Ok(None);
    }
    writeln!(out, "Wrote {}", path.display())?;
    Ok(Some(Event::wrote(HookEvent::Export, path)))
}

/// `vitae site serve`: runs until it is stopped (Ctrl-C), or the server
/// fails. It fires no hooks: a preview publishes nothing.
fn run_site_serve(
    store: &Store,
    args: &SiteServeArgs,
    out: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    let options = site::Options::now(args.pdf);
    let mut preview = site::serve::Preview::start(store, options, args.port)?;
    report_preview(&preview.rebuild(), out)?;
    writeln!(
        out,
        "Serving http://{}/ (built in {}; Ctrl-C stops)",
        preview.address(),
        site::serve::PREVIEW
    )?;
    loop {
        out.flush()?;
        if let Some(outcome) = preview.step()? {
            report_preview(&outcome, out)?;
        }
    }
}

/// Prints what one build of a preview came to.
fn report_preview(outcome: &site::serve::Outcome, out: &mut dyn Write) -> std::io::Result<()> {
    match outcome {
        Ok(built) => writeln!(
            out,
            "Built {} {}",
            plural(built.pages.len(), "page"),
            counts(&built.written)
        ),
        Err(err) => writeln!(
            out,
            "Build failed (the last good build is still served):\n{err}"
        ),
    }
}

/// `vitae site init`.
fn run_site_init(store: &Store, out: &mut dyn Write) -> Fired {
    let made = site::init::init(store)?;
    if made.is_empty() {
        writeln!(
            out,
            "Nothing to start: the home page, site/static/, site/templates/ and [site] are there"
        )?;
    }
    for item in made {
        writeln!(out, "Created {item}")?;
    }
    writeln!(
        out,
        "Next: `vitae site serve` previews it at http://{}:{}/ as you edit, \
         and `vitae site build` writes it to {}/ (`vitae site workflow` publishes \
         it with GitHub Pages on every push)",
        site::serve::HOST,
        site::serve::PORT,
        store.settings().map_or_else(
            |_| site::settings::OUT.to_owned(),
            |settings| settings.site.out
        )
    )?;
    Ok(None)
}

/// `vitae site build`.
fn run_site_build(store: &Store, args: &SiteBuildArgs, out: &mut dyn Write) -> Fired {
    let loaded = store.load()?;
    let options = site::Options::now(!args.no_pdf);
    let folder = args
        .out
        .clone()
        .unwrap_or_else(|| loaded.settings.site.out_dir(store));
    let built = site::build(store, &loaded, &options, &folder)?;
    writeln!(
        out,
        "Built {} into {} {}",
        plural(built.pages.len(), "page"),
        built.out.display(),
        counts(&built.written)
    )?;
    Ok(built.event())
}

/// What a site build changed: `(3 files changed, 1 removed)`.
fn counts(written: &site::write::Written) -> String {
    let changed = plural(written.changed, "file");
    format!("({changed} changed, {} removed)", written.removed)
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
            only: None,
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
        Outcome::Preview(_, text) => write!(out, "{text}")?,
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
    let changed = edit::update(store, &args.section, &args.id, &ops)?;
    print_changed(("Changed", "in"), &changed, out)
}

/// `vitae end`.
fn run_end(store: &Store, args: &EndArgs, out: &mut dyn Write) -> Fired {
    let changed = edit::end(store, &args.section, &args.id, args.date)?;
    print_changed(("Ended", "in"), &changed, out)
}

/// One line saying what a change did, from a verb and a preposition:
/// `Added data-2025 to presentations.yml`.
fn print_changed((verb, place): (&str, &str), changed: &Changed, out: &mut dyn Write) -> Fired {
    let (ids, files) = (changed.ids.join(", "), changed.files.join(", "));
    writeln!(out, "{verb} {ids} {place} {files}")?;
    Ok(Some(Event::change(changed)))
}

/// `vitae init`.
fn run_init(
    store: &Store,
    args: &InitArgs,
    ask: Option<&mut dyn Ask>,
    out: &mut dyn Write,
) -> anyhow::Result<ExitCode> {
    let cv = init::init(store, args.from.as_deref(), args.name.as_deref())?;
    writeln!(out, "Created {}", store.dir().display())?;
    print_overview(&query::overview(&cv), out)?;
    offer_workflow(store, args.workflow, ask, out)?;
    Ok(ExitCode::SUCCESS)
}

/// After `vitae init`: adds the Pages workflow when `wanted`, or when asked
/// at a terminal and the answer is yes. A failure leaves the new folder as
/// it is, and says so.
fn offer_workflow(
    store: &Store,
    wanted: bool,
    ask: Option<&mut dyn Ask>,
    out: &mut dyn Write,
) -> anyhow::Result<()> {
    let branch = site::workflow::branch(store);
    let question = format!(
        "Publish the website with GitHub Pages on every push to {branch} (adds {})?",
        site::workflow::FILE
    );
    let wanted = match ask {
        _ if wanted => true,
        Some(ask) => ask.confirm(&question)?,
        None => false,
    };
    if wanted {
        run_site_workflow(store, Some(&branch), out).map_err(|err| {
            anyhow::anyhow!(
                "{err}\nThe data folder is ready; once that is fixed, `vitae site workflow` adds \
                 the workflow."
            )
        })?;
    }
    Ok(())
}

/// `vitae site workflow`: writes it, and says what else GitHub needs.
fn run_site_workflow(store: &Store, branch: Option<&str>, out: &mut dyn Write) -> Fired {
    let branch = branch.map_or_else(|| site::workflow::branch(store), str::to_owned);
    let done = match site::workflow::install(store, &branch)? {
        site::workflow::Installed::Created => "Created",
        site::workflow::Installed::Updated => "Updated",
        site::workflow::Installed::Unchanged => "Unchanged",
    };
    writeln!(
        out,
        "{done} {}: every push to {branch} builds the website and publishes it with GitHub \
         Pages.\nNext: push this folder to GitHub as a repository of its own; in its Settings > \
         Pages set Source to \"GitHub Actions\", then re-run the workflow from the Actions tab.\n\
         Every link on the site starts with `/`, so serve it from a domain's root: name the \
         repository <you>.github.io, or set a custom domain in Settings > Pages.\n\
         The workflow installs vitae from {}, which must be public.",
        site::workflow::FILE,
        site::REPOSITORY
    )?;
    if site::workflow::private_unlisted(store) {
        writeln!(
            out,
            "In a public repository every file is public: list private.yml in .gitignore \
             (the site never needs it)."
        )?;
    }
    Ok(None)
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

/// `vitae render`, or with `--list` what it takes. A render with contact
/// details, or a trial, fires no hooks ([`render::Options::fires_hooks`]):
/// a hook may publish the file.
fn run_render(store: &Store, args: &RenderArgs, out: &mut dyn Write) -> Fired {
    if args.list {
        print_catalog(&catalog(store, &store.settings()?.style)?, out)?;
        return Ok(None);
    }
    let options = options_from(args)?;
    let loaded = store.load()?;
    let written = render::render(store, &loaded, &options)?;
    writeln!(out, "Wrote {}", written.display())?;
    let event = Event::wrote(HookEvent::Render, &written);
    Ok(options.fires_hooks().then_some(event))
}

/// The period `args` name.
///
/// # Errors
///
/// [`Error::Usage`] when it is not one ([`query::period`]).
fn period_of(args: &PeriodArgs) -> crate::error::Result<Period> {
    query::period(args.year, args.from, args.to)
}

/// The render options `args` asks for.
fn options_from(args: &RenderArgs) -> Result<render::Options, Error> {
    let template = args.template.as_deref().unwrap_or_default();
    let format = if args.tex_only {
        Format::Tex
    } else {
        args.format.unwrap_or_default()
    };
    let colors = ColorChoices::from_pairs(&args.colors)
        .map_err(|err| Error::Usage(format!("--color: {err}")))?;
    let style = StyleOverride {
        look: args.look,
        palette: args.palette,
        colors,
    };
    Ok(render::Options {
        form: args.form,
        style,
        out_dir: args.out.clone(),
        period: period_of(&args.period)?,
        sections: args.sections.clone(),
        ..render::Options::new(template, format, args.contact)
    })
}

/// What `render` takes, one choice to a line; a palette's colours in the
/// order the header names them.
fn print_catalog(catalog: &Catalog, out: &mut dyn Write) -> std::io::Result<()> {
    print_templates(catalog, out)?;
    let formats: Vec<&str> = catalog.formats.iter().map(|f| f.name).collect();
    let names = Colors::NAMES.join(" ");
    if !catalog.pieces.is_empty() {
        let pieces = catalog.pieces.join(", ");
        writeln!(out, "pieces      {pieces} (yours, over the built-in ones)")?;
    }
    writeln!(out, "formats     {}", formats.join(", "))?;
    writeln!(out, "forms       {}", catalog.forms.join(", "))?;
    writeln!(out, "looks       {}", catalog.looks.join(", "))?;
    writeln!(out, "palettes    {names}")?;
    for palette in &catalog.palettes {
        writeln!(out, "  {:<10}{}", palette.name, hexes(&palette.colors))?;
    }
    let (look, palette) = (catalog.style.look.name(), catalog.palette);
    let colors = hexes(&catalog.style.colors);
    writeln!(out, "vitae.toml  {look}, {palette}: {colors}")
}

/// The catalog's templates, one line for each template language.
fn print_templates(catalog: &Catalog, out: &mut dyn Write) -> std::io::Result<()> {
    for (i, language) in Language::ALL.into_iter().enumerate() {
        let templates: Vec<String> = catalog
            .templates
            .iter()
            .filter(|t| t.language == language)
            .map(|t| match t.origin {
                Origin::BuiltIn => t.name.clone(),
                Origin::Own => format!("{} (yours)", t.name),
                Origin::Override => format!("{} (yours, over the built-in one)", t.name),
            })
            .collect();
        let head = if i == 0 { "templates" } else { "" };
        let language = language.extension();
        writeln!(out, "{head:<12}{language:<6}{}", templates.join(", "))?;
    }
    Ok(())
}

/// `colors` as hex, in [`Colors::named`] order.
fn hexes(colors: &Colors) -> String {
    colors.named().map(|(_, color)| color.as_str()).join(" ")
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
    let filter = Filter {
        period: period_of(&args.period)?,
        text: args.text.clone(),
    };
    let loaded = store.load()?;
    let Some(name) = &args.section else {
        if filter.is_empty() {
            let overview = query::overview(&loaded.cv);
            print(args.json, &overview, out, |o, out| print_overview(o, out))?;
        } else {
            let views = query::query_all(&loaded.cv, &filter);
            print(args.json, &views, out, |views, out| {
                print_sections(views, out)
            })?;
        }
        return Ok(ExitCode::SUCCESS);
    };
    let section = Section::parse(name, &loaded.cv)?;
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

/// Entries from several sections: each section's name and count, then its
/// entries as [`print_views`] prints them.
fn print_sections(views: &[EntryView], out: &mut dyn Write) -> std::io::Result<()> {
    for (i, section) in views.chunk_by(|a, b| a.section == b.section).enumerate() {
        if i > 0 {
            writeln!(out)?;
        }
        let name = section.first().map_or_default(|v| printable(&v.section));
        writeln!(out, "{name} ({})", section.len())?;
        print_views(section, out)?;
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

/// `text` with each control character shown as `?`, so data cannot steer
/// the terminal it is printed on.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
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
        let (id, summary) = (printable(&view.id), printable(&view.summary));
        writeln!(out, "{id:<id_width$}  {date:<date_width$}  {summary}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

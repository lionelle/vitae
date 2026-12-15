//! The MCP server: one rmcp tool per function in [`super::tools`], each
//! parsing its arguments, running the tool on a blocking thread (so the
//! server keeps answering pings and cancellations while LaTeX, the network
//! or a hook works) and returning its JSON, or its error as a tool error the
//! model can read and act on.

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde_json::Value;

use super::tools::{
    self, AddPaperRequest, AddRequest, Context, CreateSectionRequest, EndRequest, EntryRequest,
    ExportRequest, ImportRequest, QueryRequest, RenderRequest, SectionRequest, SiteBuildRequest,
    UpdateRequest,
};
use crate::error::{Error, Result};
use crate::fetch::Web;
use crate::store::Store;

/// The vitae MCP server, for one data folder.
#[derive(Clone, Debug)]
pub struct Server {
    /// The data folder.
    store: Store,
    /// The web, for DOIs and OpenAlex.
    web: Web,
    /// Whether hooks fire at all (not with `--no-hooks`, nor inside a hook).
    hooks: bool,
}

impl Server {
    /// A server for the data folder `store`.
    #[must_use]
    pub fn new(store: Store, hooks: bool) -> Self {
        Self {
            store,
            web: Web::default(),
            hooks,
        }
    }

    /// Runs `tool` with the server's context on a blocking thread, and wraps
    /// its result.
    async fn run<F>(&self, tool: F) -> CallToolResult
    where
        F: FnOnce(&Context<'_>) -> Result<Value> + Send + 'static,
    {
        let (store, web, hooks) = (self.store.clone(), self.web.clone(), self.hooks);
        let task = tokio::task::spawn_blocking(move || {
            let ctx = Context {
                store: &store,
                http: &web,
                hooks,
            };
            reply(tool(&ctx))
        });
        let stopped = |err| reply(Err(Error::internal("the tool stopped", err)));
        task.await.unwrap_or_else(stopped)
    }
}

/// A tool's result: its JSON object, or its error as a tool error.
fn reply(result: Result<Value>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::structured(value),
        Err(err) => CallToolResult::error(vec![ContentBlock::text(err.to_string())]),
    }
}

#[tool_router]
impl Server {
    /// `check`.
    #[tool(
        description = "Check the data folder: every error and warning, and how many entries it holds.",
        annotations(read_only_hint = true)
    )]
    async fn check(&self) -> CallToolResult {
        self.run(|ctx| Ok(tools::check(ctx))).await
    }

    /// `list_sections`.
    #[tool(
        description = "List the sections (built-in and user-defined) with their entry counts.",
        annotations(read_only_hint = true)
    )]
    async fn list_sections(&self) -> CallToolResult {
        self.run(tools::list_sections).await
    }

    /// `describe_section`.
    #[tool(
        description = "The fields an entry in a section has (its JSON Schema): which are required and what each means. Also for `semester`, the publications and the talks.",
        annotations(read_only_hint = true)
    )]
    async fn describe_section(
        &self,
        Parameters(request): Parameters<SectionRequest>,
    ) -> CallToolResult {
        self.run(move |ctx| tools::describe_section(ctx, &request))
            .await
    }

    /// `query`.
    #[tool(
        description = "Entries with their ids, dates, summaries and fields: one section's, or every section's that pass the filters. Filter by period (year: 2006; or from and/or to: 2025-07, Fall 2025; since is from as a year) and by text. A period keeps what falls in it: talks and papers by date, positions and roles while they ran, courses by their terms; undated entries are left out, but for one still going (a project with no start) in a period with no end.",
        annotations(read_only_hint = true)
    )]
    async fn query(&self, Parameters(request): Parameters<QueryRequest>) -> CallToolResult {
        self.run(move |ctx| tools::query(ctx, &request)).await
    }

    /// `get_entry`.
    #[tool(
        description = "One entry, by section and id.",
        annotations(read_only_hint = true)
    )]
    async fn get_entry(&self, Parameters(request): Parameters<EntryRequest>) -> CallToolResult {
        self.run(move |ctx| tools::get_entry(ctx, &request)).await
    }

    /// `add_entry`.
    #[tool(
        description = "Add an entry to a section (or a term to a course with section `semester`). Validated before it is written; fires the hooks.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    async fn add_entry(&self, Parameters(request): Parameters<AddRequest>) -> CallToolResult {
        self.run(move |ctx| tools::add_entry(ctx, request)).await
    }

    /// `update_entry`.
    #[tool(
        description = "Change an entry: `set` fields (null removes one), `push` onto list fields. Publications and talks take their BibTeX field names (eventtitle, eventdates, author, cvshort), not the names query returns them with (event, event_dates, speakers, short). Validated before it is written; fires the hooks.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    async fn update_entry(&self, Parameters(request): Parameters<UpdateRequest>) -> CallToolResult {
        self.run(move |ctx| tools::update_entry(ctx, request)).await
    }

    /// `end_entry`.
    #[tool(
        description = "End a position, service role, project or dated entry: set its end date (the current year when none is given).",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    async fn end_entry(&self, Parameters(request): Parameters<EndRequest>) -> CallToolResult {
        self.run(move |ctx| tools::end_entry(ctx, &request)).await
    }

    /// `create_section`.
    #[tool(
        description = "Create a user-defined section (skills, memberships, honors, …) with a layout: categories, list or dated.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    async fn create_section(
        &self,
        Parameters(request): Parameters<CreateSectionRequest>,
    ) -> CallToolResult {
        self.run(move |ctx| tools::create_section(ctx, request))
            .await
    }

    /// `add_paper_from_doi`.
    #[tool(
        description = "Add a publication by DOI: BibTeX from doi.org (or Crossref), plus optional fields such as venueshort or award.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn add_paper_from_doi(
        &self,
        Parameters(request): Parameters<AddPaperRequest>,
    ) -> CallToolResult {
        self.run(move |ctx| tools::add_paper_from_doi(ctx, request))
            .await
    }

    /// `pubs_import`.
    #[tool(
        description = "The author's works on OpenAlex that are not in the .bib yet: dry_run lists them (with OpenAlex ids) and the BibTeX they would add; otherwise imports them (or only the ids in `works`), marked cvreview.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn pubs_import(&self, Parameters(request): Parameters<ImportRequest>) -> CallToolResult {
        self.run(move |ctx| tools::pubs_import(ctx, &request)).await
    }

    /// `pubs_sync`.
    #[tool(
        description = "Import every new work from OpenAlex, marked cvreview. The same as pubs_import with no arguments.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        )
    )]
    async fn pubs_sync(&self) -> CallToolResult {
        self.run(|ctx| tools::pubs_import(ctx, &ImportRequest::default()))
            .await
    }

    /// `render_options`.
    #[tool(
        description = "Every choice render takes: the templates (built in and the data folder's own), formats, forms, looks, palettes with their seven colours, and the style vitae.toml sets now.",
        annotations(read_only_hint = true)
    )]
    async fn render_options(&self) -> CallToolResult {
        self.run(tools::render_options).await
    }

    /// `render`.
    #[tool(
        description = "Render a CV (long, short, resume, or a custom template) as PDF, TeX, one HTML page or Markdown into the data folder's out/, and return the file (and Markdown's text, ready to use, unless it holds contact details, which stay in their file). form gives a template another CV's data; style overrides vitae.toml's look, palette and any of the seven colours for this render only (render_options lists every choice). sections keeps only those (list_sections names them), even ones the CV leaves out; year, or from and/or to, keep only what falls in that period (an academic year: from 2025-07, to 2026-06), named under the person's name. contact=true adds phone, email and address, to a file of its own. Choices other than the usual go into the file name. Hooks fire only for a usual render: not with contact, nor with its own form, style, period or sections.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    async fn render(&self, Parameters(request): Parameters<RenderRequest>) -> CallToolResult {
        self.run(move |ctx| tools::render(ctx, &request)).await
    }

    /// `export`.
    #[tool(
        description = "The public JSON snapshot for a website (never private.yml): returned, or written to a .json file `to` (relative to the data folder; only a missing file or an earlier export is replaced).",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    async fn export(&self, Parameters(request): Parameters<ExportRequest>) -> CallToolResult {
        self.run(move |ctx| tools::export(ctx, &request)).await
    }

    /// `site_build`.
    #[tool(
        description = "Build the website (vitae site build) from the public data only, never private.yml, into the folder vitae.toml's [site] out names, and return its pages and how many files changed or went. Only files an earlier build wrote are replaced or removed. The site hooks fire when a file changed, often to publish the site. no_pdf=true leaves out the PDFs, which also removes the ones an earlier build put on the site (and the hooks publish that): use it only when the user asks.",
        annotations(read_only_hint = false, destructive_hint = true)
    )]
    async fn site_build(
        &self,
        Parameters(request): Parameters<SiteBuildRequest>,
    ) -> CallToolResult {
        self.run(move |ctx| tools::site_build(ctx, &request)).await
    }

    /// `site_pages`.
    #[tool(
        description = "The pages a website build would make: each address and title, the built-in page it is or takes the place of (home, research, teaching, service, projects, news, cv, 404), the file in site/pages/ it comes from (none for a page of the theme), and its place in the default menu.",
        annotations(read_only_hint = true)
    )]
    async fn site_pages(&self) -> CallToolResult {
        self.run(tools::site_pages).await
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "rmcp's #[tool_handler] generates async trait methods that need not await"
)]
#[tool_handler(
    name = "vitae",
    instructions = "vitae keeps one person's CV as data: YAML files per section, and \
publications and talks in one BibTeX file (a talk is an entry whose keywords include \
`talk`). Sections have entries with stable ids; list_sections shows \
them, describe_section gives an entry's fields, and query/get_entry read entries. add_entry, \
update_entry and end_entry change entries; every change is validated like `vitae check` \
before anything is written, and fires the folder's hooks (their output comes back in the \
result). Publications and talks take BibTeX field names plus `date` and `key`, and a \
publication `kind` (a talk's kind is its `type`: Keynote, Panelist). \
add_paper_from_doi adds a paper by DOI; pubs_import lists (dry_run) or imports the \
author's new works from OpenAlex, marked `cvreview` and kept off the CVs and the export: once \
the user has checked one, clear it with update_entry (section publications or talks, set \
{\"cvreview\": null}). export returns the public JSON snapshot; render builds a CV, as PDF, \
TeX, HTML or Markdown, in vitae.toml's style or one of its own, for a period or some sections; render_options lists the templates, looks, \
palettes and colours it takes. site_pages lists the website's pages and site_build builds it \
into vitae.toml's [site] out. Nothing here reads private.yml except render with contact=true \
(and site_build, only to make sure no page publishes it)."
)]
impl ServerHandler for Server {}

#[cfg(test)]
mod tests;

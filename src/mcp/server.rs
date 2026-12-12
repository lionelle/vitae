//! The MCP server: one rmcp tool per function in [`super::tools`], each
//! parsing its arguments, running the tool and returning its JSON (or its
//! error, as a tool error the model can read and act on).

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde_json::Value;

use super::tools::{
    self, AddRequest, Ctx, DoiRequest, EndRequest, EntryRequest, ExportRequest, ImportRequest,
    QueryRequest, RenderRequest, SectionNewRequest, SectionRequest, UpdateRequest,
};
use crate::error::Result;
use crate::fetch::Web;
use crate::store::Store;

/// The vitae MCP server, for one data folder.
#[derive(Clone, Debug)]
pub struct Server {
    /// The data folder.
    store: Store,
    /// The web, for DOIs and OpenAlex.
    web: Web,
    /// Whether hooks fire after changes (not when vitae runs inside a hook).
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

    /// Runs `tool` with the server's context, and wraps its result.
    fn run(&self, tool: impl FnOnce(&Ctx<'_>) -> Result<Value>) -> CallToolResult {
        let ctx = Ctx {
            store: &self.store,
            http: &self.web,
            hooks: self.hooks,
        };
        reply(tool(&ctx))
    }
}

/// A tool's result: its JSON, or its error as a tool error.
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
    fn check(&self) -> CallToolResult {
        self.run(tools::check)
    }

    /// `list_sections`.
    #[tool(
        description = "List the sections (built-in and user-defined) with their entry counts.",
        annotations(read_only_hint = true)
    )]
    fn list_sections(&self) -> CallToolResult {
        self.run(tools::list_sections)
    }

    /// `describe_section`.
    #[tool(
        description = "The fields an entry in a section has (its JSON Schema): which are required and what each means.",
        annotations(read_only_hint = true)
    )]
    fn describe_section(&self, Parameters(request): Parameters<SectionRequest>) -> CallToolResult {
        self.run(|ctx| tools::describe_section(ctx, &request))
    }

    /// `query`.
    #[tool(
        description = "A section's entries with their ids, dates, summaries and fields; filter by year (since) or text.",
        annotations(read_only_hint = true)
    )]
    fn query(&self, Parameters(request): Parameters<QueryRequest>) -> CallToolResult {
        self.run(|ctx| tools::query(ctx, &request))
    }

    /// `get_entry`.
    #[tool(
        description = "One entry, by section and id.",
        annotations(read_only_hint = true)
    )]
    fn get_entry(&self, Parameters(request): Parameters<EntryRequest>) -> CallToolResult {
        self.run(|ctx| tools::get_entry(ctx, &request))
    }

    /// `add_entry`.
    #[tool(
        description = "Add an entry to a section (or a term to a course with section `semester`). Validated before it is written; fires the hooks.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn add_entry(&self, Parameters(request): Parameters<AddRequest>) -> CallToolResult {
        self.run(|ctx| tools::add_entry(ctx, request))
    }

    /// `update_entry`.
    #[tool(
        description = "Change an entry: `set` fields (null removes one), `push` onto list fields. Validated before it is written; fires the hooks.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn update_entry(&self, Parameters(request): Parameters<UpdateRequest>) -> CallToolResult {
        self.run(|ctx| tools::update_entry(ctx, request))
    }

    /// `end_entry`.
    #[tool(
        description = "End a position, service role or dated entry: set its end date (this year when none is given).",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn end_entry(&self, Parameters(request): Parameters<EndRequest>) -> CallToolResult {
        self.run(|ctx| tools::end_entry(ctx, &request))
    }

    /// `create_section`.
    #[tool(
        description = "Create a user-defined section (skills, memberships, honors, …) with a layout: categories, list or dated.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn create_section(&self, Parameters(request): Parameters<SectionNewRequest>) -> CallToolResult {
        self.run(|ctx| tools::create_section(ctx, request))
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
    fn add_paper_from_doi(&self, Parameters(request): Parameters<DoiRequest>) -> CallToolResult {
        self.run(|ctx| tools::add_paper_from_doi(ctx, request))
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
    fn pubs_import(&self, Parameters(request): Parameters<ImportRequest>) -> CallToolResult {
        self.run(|ctx| tools::pubs_import(ctx, &request))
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
    fn pubs_sync(&self) -> CallToolResult {
        self.run(|ctx| tools::pubs_import(ctx, &ImportRequest::default()))
    }

    /// `render`.
    #[tool(
        description = "Render a CV (long, short, resume, or a custom template) to PDF in the data folder's out/; contact=true adds phone, email and address.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn render(&self, Parameters(request): Parameters<RenderRequest>) -> CallToolResult {
        self.run(|ctx| tools::render(ctx, &request))
    }

    /// `export`.
    #[tool(
        description = "The public JSON snapshot for a website (never private.yml): returned, or written to `to`.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn export(&self, Parameters(request): Parameters<ExportRequest>) -> CallToolResult {
        self.run(|ctx| tools::export(ctx, &request))
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "rmcp's #[tool_handler] generates async trait methods that need not await"
)]
#[tool_handler(
    name = "vitae",
    instructions = "vitae keeps one person's CV as data: YAML files per section and \
publications in a BibTeX file. Sections have entries with stable ids; list_sections shows \
them, describe_section gives an entry's fields, and query/get_entry read entries. add_entry, \
update_entry and end_entry change entries; every change is validated like `vitae check` \
before anything is written, and fires the folder's hooks (their output comes back in the \
result). Publications take BibTeX field names plus `kind`, `date` and `key`. \
add_paper_from_doi adds a paper by DOI; pubs_import lists (dry_run) or imports the \
author's new works from OpenAlex, marked `cvreview` until the user has checked them. export \
returns the public JSON snapshot; render builds a CV. Nothing here reads private.yml except \
render with contact=true."
)]
impl ServerHandler for Server {}

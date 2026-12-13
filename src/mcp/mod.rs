//! `vitae mcp`: the CV as an MCP server over stdio, for an assistant to
//! query and change.
//!
//! ```text
//! src/mcp/
//! ├── mod.rs     # this file: run the server
//! ├── server.rs  # the rmcp tools: parse arguments, call `tools`, wrap results
//! └── tools.rs   # what each tool does, over the same library as the CLI
//! ```
//!
//! **stdout is the JSON-RPC stream.** Nothing else may write to it: hooks'
//! output is captured into the tool results, the programs vitae runs get no
//! stdout, and messages go to stderr. Register the server with
//! `claude mcp add vitae -- vitae mcp`.

pub mod server;
pub mod tools;

use rmcp::ServiceExt;

use crate::error::{Error, Result};
use crate::store::Store;
use server::Server;

/// Serves the data folder `store` over stdio until the client goes away.
/// Hooks fire after changes unless `hooks` is false.
///
/// # Errors
///
/// [`Error::External`] when the server cannot start or its transport
/// fails.
pub fn run(store: Store, hooks: bool) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| failed(&err))?;
    runtime.block_on(async move {
        let transport = rmcp::transport::stdio();
        let service = Server::new(store, hooks)
            .serve(transport)
            .await
            .map_err(|err| failed(&err))?;
        let stopped = |err| Error::internal("the MCP server stopped", err);
        service.waiting().await.map_err(stopped)?;
        Ok(())
    })
}

/// [`Error::External`] for the MCP server.
fn failed(err: &dyn std::fmt::Display) -> Error {
    Error::External {
        tool: "vitae mcp".into(),
        message: err.to_string(),
    }
}

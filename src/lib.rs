//! `vitae` keeps the facts of a CV in one data folder — YAML for most sections,
//! BibTeX for publications — and turns them into long and short academic CVs
//! and a one-page résumé (LaTeX), a JSON snapshot for a website, and an MCP
//! server for adding and querying entries.
//!
//! The CLI ([`cli`]) and the MCP server (`mcp`, behind the default `mcp`
//! feature) are two thin shells over this library: they parse arguments and
//! dispatch, and everything with logic lives in the modules they call, so
//! both get the same validation and fire the same hooks.

pub mod check;
pub mod cite;
pub mod cli;
pub mod config;
pub mod date;
pub mod edit;
pub mod error;
pub mod export;
pub mod fetch;
mod fsutil;
pub mod hooks;
pub mod id;
pub mod import;
pub mod init;
mod latex;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod model;
pub mod problem;
pub mod prompt;
pub mod pubs;
pub mod query;
pub mod render;
pub mod rich;
pub mod schema;
pub mod store;
pub mod style;
#[cfg(test)]
mod testing;
pub mod tools;

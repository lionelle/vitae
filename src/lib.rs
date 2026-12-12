//! `vitae` keeps the facts of a CV in one data folder — YAML for most sections,
//! BibTeX for publications — and turns them into long and short LaTeX CVs, a
//! JSON snapshot for a website, and an MCP server for adding and querying
//! entries.
//!
//! The binary is a thin shell over this library: [`cli`] parses arguments and
//! dispatches, and everything with logic lives in the modules it calls.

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
pub mod tools;

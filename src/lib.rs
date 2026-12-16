//! `vitae` keeps the facts of one person's CV in one data folder (YAML for
//! most sections, BibTeX for publications and talks) and turns them into
//! long and short academic CVs and a one-page résumé, a JSON snapshot for a
//! website, and an MCP server for adding and querying entries.
//!
//! # Two shells over one library
//!
//! The CLI ([`cli`]) and the MCP server (`mcp`, behind the default `mcp`
//! feature) parse, dispatch and print; everything with logic lives in the
//! modules they call, so both get the same validation and fire the same
//! hooks.
//!
//! # From a data folder to a file
//!
//! 1. [`config`] finds the data folder (`--data`, `$VITAE_DIR`, `data_dir`
//!    in `~/.config/vitae/config.toml`, then `~/.local/share/vitae`) and
//!    defines its `vitae.toml` ([`config::Settings`]), whose `[style]` is
//!    [`style`].
//! 2. [`store`] loads the folder into a [`model::Cv`] (one file per section,
//!    [`model`]; publications and talks from the `.bib`, [`model::bib`]),
//!    collecting every [`problem`] on the way; [`check`] reports them, with
//!    the programs a PDF needs ([`tools`]).
//! 3. [`render::view`] makes the [`render::view::Document`] one form shows:
//!    every rule about what a form keeps lives there. [`cite`] writes the
//!    citations and talks as styled text ([`rich`]).
//! 4. A template fills it in ([`render::tex`] for TeX, [`render::html`]
//!    for HTML, [`render::md`] for Markdown) and a [`render::Format`]
//!    finishes the file: a PDF through latexmk ([`render::pdf`]), or the
//!    TeX, web page or Markdown itself.
//!    [`render::catalog`] lists every choice a render takes: templates,
//!    formats, forms, looks and palettes.
//! 5. [`export`] makes the public JSON snapshot instead, and [`site`] a
//!    whole website from the same public data ([`export::public`]).
//!
//! # Changing the data
//!
//! [`edit`] makes every change the same way: lock the folder, load it,
//! change one file's entries (a YAML entry through its JSON form, a `.bib`
//! entry as text), check the whole folder as `vitae check` would, and only
//! then write. [`prompt`] asks for an entry's fields from its JSON Schema
//! ([`edit::entries::add_schema`]); [`schema`] writes each data file's
//! schema to `.schema/` for editors. [`fetch`] reads a DOI
//! (doi.org, Crossref) or an author's works (OpenAlex) through the
//! [`fetch::Http`] trait, which tests answer with recorded responses, and
//! [`pubs`] imports the new works for review. [`init`] and [`import`] start a
//! folder. After a change, a render, an export or a site build, [`hooks`]
//! runs the commands `vitae.toml` names.
//!
//! # What stays private
//!
//! `private.yml` (phone, email, address) is read only for a render with
//! contact details, and by a site build to make sure no page publishes it
//! (and copied in once by `vitae init --from`); that render writes a file
//! of its own, readable by its owner only, and fires no hooks. The export
//! never reads it. In templates every value is TeX-, HTML- or
//! Markdown-escaped ([`render::tex`], [`render::html`], [`render::md`]), so
//! no CV text or web record can run TeX, write HTML into a page or make
//! Markdown markup.
//!
//! # Shared pieces
//!
//! [`error`] (the error type, and the binary's exit codes), [`date`] (the
//! one `Date`, and the `Period`s that keep entries by it), [`id`] (entry ids
//! and slugs), [`link`] (what a link may be), and [`query`] (`vitae list`,
//! the MCP `query` tool, and `within`, the part of a CV a period keeps).
//!
//! # These pages
//!
//! `scripts/code-docs.sh` builds them, private items included, into
//! `docs/code/`, where they are committed (`--check` fails when they are
//! out of date).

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
pub mod link;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod model;
pub mod problem;
mod process;
pub mod prompt;
pub mod pubs;
pub mod query;
pub mod render;
pub mod rich;
pub mod schema;
pub mod site;
pub mod store;
pub mod style;
#[cfg(test)]
mod testing;
pub mod tools;

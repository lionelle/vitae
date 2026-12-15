//! A site's own pages: the Markdown and HTML files in `<data>/site/pages/`,
//! each with optional front matter, and where each one is served.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::theme::NOT_FOUND;
use crate::error::{Error, Result};
use crate::fsutil::{is_hidden, read_optional, walk};

/// The folder, inside `site/`, that holds the pages.
pub const DIR: &str = "pages";

/// The name of the page a folder serves at its own address (`index.md` at
/// `/`, `talks/index.md` at `/talks/`).
pub const INDEX: &str = "index";

/// The file that serves a folder's address.
pub const INDEX_FILE: &str = "index.html";

/// The page file `source` (relative to `site/pages/`) as messages name it,
/// relative to the data folder: `site/pages/research.md`.
#[must_use]
pub fn source_path(source: &str) -> String {
    super::settings::site_path(&format!("{DIR}/{source}"))
}

/// What a page is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Markdown, made HTML after its template is filled in.
    Markdown,
    /// HTML as it is.
    Html,
}

/// A page's front matter: the YAML between `---` lines at its top.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrontMatter {
    /// Its title, in the browser tab and as its heading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// A sentence about it, for search engines and link previews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The layout it goes in (a template, without `.html.j2`); the theme's
    /// `layout` by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// Its place in the menu, lowest first; a page without one is not in
    /// the menu (unless `[site] nav` lists it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav: Option<u32>,
    /// Where it is served instead of where its file says (`/about/`, or
    /// `/404.html` for a file of that name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permalink: Option<String>,
}

/// A page of the user's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Its file, relative to `site/pages/`, for messages.
    pub source: String,
    /// What it is written in.
    pub kind: Kind,
    /// Its front matter.
    pub meta: FrontMatter,
    /// Its body: a template, in Markdown or HTML.
    pub body: String,
    /// Where it is served (`/research/`).
    pub url: String,
}

/// Every page in `dir` (`<data>/site/pages/`), in path order; none when
/// there is no such folder.
///
/// # Errors
///
/// When a file cannot be read, its front matter is not what a page takes,
/// or it would be served somewhere a site cannot hold (outside the site).
pub fn read(dir: &Path) -> Result<Vec<Page>> {
    let mut pages: Vec<Page> = Vec::new();
    for (path, source) in walk(dir, |_| false)? {
        let Some(kind) = kind_of(&source) else {
            continue;
        };
        let text = read_optional(&path)?.unwrap_or_default();
        let named = |err: String| Error::format(source_path(&source), err);
        let (meta, body) = split(&text).map_err(named)?;
        let url = match &meta.permalink {
            Some(link) => permalink(link).map_err(named)?,
            None => url_of(&source).map_err(named)?,
        };
        if let Some(other) = pages.iter().find(|page| page.url == url) {
            return Err(Error::Usage(format!(
                "{} and {} are both served at {url}; give one a permalink",
                source_path(&other.source),
                source_path(&source)
            )));
        }
        pages.push(Page {
            source,
            kind,
            meta,
            body: body.to_owned(),
            url,
        });
    }
    Ok(pages)
}

/// What the file `source` is written in, from its extension; `None` for
/// anything that is not a page (a note, a stray file).
fn kind_of(source: &str) -> Option<Kind> {
    match Path::new(source).extension()?.to_str()? {
        "md" | "markdown" => Some(Kind::Markdown),
        "html" | "htm" => Some(Kind::Html),
        _ => None,
    }
}

/// `text`'s front matter and its body: YAML between a first line of `---`
/// and the next such line, or none.
fn split(text: &str) -> std::result::Result<(FrontMatter, &str), String> {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return Ok((FrontMatter::default(), text));
    };
    let Some((yaml, body)) = rest
        .split_once("\n---\n")
        .or_else(|| rest.split_once("\n---\r\n"))
    else {
        return Err("front matter starts with `---` but has no closing `---` line".to_owned());
    };
    let meta = if yaml.trim().is_empty() {
        FrontMatter::default()
    } else {
        serde_norway::from_str(yaml).map_err(|err| format!("front matter: {err}"))?
    };
    Ok((meta, body))
}

/// Where the page file `source` (relative to `site/pages/`) is served:
/// `index.md` at `/`, `research.md` at `/research/`, `talks/index.md` at
/// `/talks/`, and `404.md` at `/404.html`, where hosts look for it.
fn url_of(source: &str) -> std::result::Result<String, String> {
    let stem = source.rsplit_once('.').map_or(source, |(stem, _)| stem);
    if stem == NOT_FOUND.name {
        return Ok(NOT_FOUND.url.to_owned());
    }
    let folder = if stem == INDEX {
        ""
    } else {
        stem.strip_suffix(&format!("/{INDEX}")).unwrap_or(stem)
    };
    if folder.is_empty() {
        return Ok("/".to_owned());
    }
    permalink(&format!("/{folder}/"))
}

/// `link` as a page's address, when it is one a site can hold: it starts
/// with `/`, and each part between slashes is a plain name (letters,
/// digits, `-`, `_`, `.`, never starting with `.`). A last part with an
/// extension (`/404.html`) is a file of that name; anything else is a
/// folder, served from its `index.html`.
///
/// # Errors
///
/// What is wrong with `link`.
pub fn permalink(link: &str) -> std::result::Result<String, String> {
    let Some(path) = link.strip_prefix('/') else {
        return Err(format!("`{link}` must start with `/`"));
    };
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if let Some(bad) = parts.iter().find(|part| !is_part(part)) {
        return Err(format!("`{link}` has `{bad}`, which is no plain name"));
    }
    let file = parts.last().is_some_and(|last| last.contains('.')) && !link.ends_with('/');
    let joined = parts.join("/");
    Ok(match (joined.is_empty(), file) {
        (true, _) => "/".to_owned(),
        (false, true) => format!("/{joined}"),
        (false, false) => format!("/{joined}/"),
    })
}

/// Whether `part` is a plain name in a page's address: letters, digits,
/// `-`, `_` and `.`, not starting with `.` (a hidden file, `..`).
fn is_part(part: &str) -> bool {
    !is_hidden(part)
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The file, relative to the built site, that serves `url`: a folder's
/// `index.html`, or the file a file address names.
#[must_use]
pub fn file_for(url: &str) -> String {
    let path = url.trim_start_matches('/');
    if path.is_empty() {
        INDEX_FILE.to_owned()
    } else if url.ends_with('/') {
        format!("{path}{INDEX_FILE}")
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests;

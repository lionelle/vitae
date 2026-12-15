//! HTML output: escaping, styled text, and the template environment.
//!
//! Templates use Jinja's own delimiters (`{{ value }}`, `{% block %}`,
//! `{# comment #}`), which HTML never clashes with and which read like
//! Nunjucks. Every value a template prints is HTML-escaped, except output
//! that is HTML already: macro output and the `rich` filter (styled text).
//! The `url` filter only lets a safe link target through; printing it then
//! escapes it like any value. What the languages share (the environment,
//! the formatter, the loader) is in `render/markup.rs`.

use std::path::PathBuf;

use minijinja::value::Value;
use minijinja::{AutoEscape, Environment};

use super::markup::{self, Markup};

use crate::link;
use crate::rich::{Rich, Style};

/// The built-in templates, by file name. `cv.html.j2` is the page every
/// form shares (the document holds only what its form shows), its sections
/// in `cv-sections.html.j2`; `macros.html.j2` holds its macros, and
/// `cv.css.j2` its style. The rest is the website's theme (`vitae site
/// build`): its layouts, style, built-in pages and list partials.
pub const BUILT_IN: [(&str, &str); 22] = [
    (
        "macros.html.j2",
        include_str!("../../templates/macros.html.j2"),
    ),
    ("cv.css.j2", include_str!("../../templates/cv.css.j2")),
    ("cv.html.j2", include_str!("../../templates/cv.html.j2")),
    (
        "cv-sections.html.j2",
        include_str!("../../templates/cv-sections.html.j2"),
    ),
    ("long.html.j2", include_str!("../../templates/long.html.j2")),
    (
        "short.html.j2",
        include_str!("../../templates/short.html.j2"),
    ),
    (
        "resume.html.j2",
        include_str!("../../templates/resume.html.j2"),
    ),
    (
        "layout.html.j2",
        include_str!("../../templates/site/layout.html.j2"),
    ),
    (
        "home.html.j2",
        include_str!("../../templates/site/home.html.j2"),
    ),
    (
        "site.css.j2",
        include_str!("../../templates/site/site.css.j2"),
    ),
    (
        "sitemap.xml.j2",
        include_str!("../../templates/site/sitemap.xml.j2"),
    ),
    (
        "partials/lists.html.j2",
        include_str!("../../templates/site/partials/lists.html.j2"),
    ),
    (
        "partials/project.html.j2",
        include_str!("../../templates/site/partials/project.html.j2"),
    ),
    (
        "partials/project-parts.html.j2",
        include_str!("../../templates/site/partials/project-parts.html.j2"),
    ),
    (
        "partials/social.html.j2",
        include_str!("../../templates/site/partials/social.html.j2"),
    ),
    (
        "pages/research.html.j2",
        include_str!("../../templates/site/pages/research.html.j2"),
    ),
    (
        "pages/teaching.html.j2",
        include_str!("../../templates/site/pages/teaching.html.j2"),
    ),
    (
        "pages/service.html.j2",
        include_str!("../../templates/site/pages/service.html.j2"),
    ),
    (
        "pages/projects.html.j2",
        include_str!("../../templates/site/pages/projects.html.j2"),
    ),
    (
        "pages/news.html.j2",
        include_str!("../../templates/site/pages/news.html.j2"),
    ),
    (
        "pages/cv.html.j2",
        include_str!("../../templates/site/pages/cv.html.j2"),
    ),
    (
        "pages/404.html.j2",
        include_str!("../../templates/site/pages/404.html.j2"),
    ),
];

/// `text` with HTML's special characters escaped, for text and for
/// attribute values alike: `&`, `<`, `>`, `"` and `'`. Line breaks and
/// square brackets are written as character references too: a browser
/// shows them the same, but a value printed into a Markdown page can then
/// never start a link, an image, a link definition or a new block (a
/// Markdown parser treats a character reference as text).
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '[' => out.push_str("&#91;"),
            ']' => out.push_str("&#93;"),
            c => out.push(c),
        }
    }
    out
}

/// One span as HTML. Awards are `<span class="award">`, which the
/// stylesheet sets apart.
fn span(text: &str, style: Style, url: Option<&str>) -> String {
    let shown = escape(text);
    let styled = match style {
        Style::Plain => shown,
        Style::Strong => format!("<strong>{shown}</strong>"),
        Style::Emph => format!("<em>{shown}</em>"),
        Style::Award => format!(r#"<span class="award">{shown}</span>"#),
    };
    match url.filter(|url| link::is_web_link(url)) {
        Some(url) => format!(r#"<a href="{}">{styled}</a>"#, escape(url)),
        // `vitae check` refuses other links; should one get here, it shows
        // as text rather than a link a reader might follow.
        None => styled,
    }
}

/// `rich` as HTML.
#[must_use]
pub fn rich(rich: &Rich) -> String {
    markup::rich(rich, span)
}

/// The `url` filter: a link target for `href`, which printing then escapes
/// as any value; empty (a link to this page) for anything but a web or
/// mail address or a site path, which `vitae check` refuses before a
/// render could get one.
fn url_filter(value: &str) -> Value {
    Value::from(if link::is_web_link(value) { value } else { "" })
}

/// The template environment. Templates are looked up in `overrides` first,
/// then among the built-in ones.
///
/// # Errors
///
/// Returns an error when the syntax configuration is invalid (it is not).
pub fn environment(overrides: Option<PathBuf>) -> Result<Environment<'static>, minijinja::Error> {
    layered(overrides.into_iter().collect())
}

/// The template environment, with templates looked up in each folder of
/// `overrides` in turn (a website's `site/templates/`, then the data
/// folder's `templates/`), then among the built-in ones.
///
/// # Errors
///
/// Returns an error when the syntax configuration is invalid (it is not).
pub fn layered(overrides: Vec<PathBuf>) -> Result<Environment<'static>, minijinja::Error> {
    let markup = Markup {
        delimiters: None,
        auto_escape: AutoEscape::Html,
        escape,
        span,
        url: url_filter,
        files: &BUILT_IN,
    };
    markup::environment(markup, overrides)
}

#[cfg(test)]
mod tests;

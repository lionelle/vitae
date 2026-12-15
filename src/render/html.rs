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

use minijinja::syntax::SyntaxConfig;
use minijinja::value::Value;
use minijinja::{AutoEscape, Environment};

use super::markup::{self, Markup};

use crate::link;
use crate::rich::{Rich, Style};

/// The built-in templates, by file name. `cv.html.j2` is the page every
/// form shares (the document holds only what its form shows);
/// `macros.html.j2` holds its macros, and `cv.css.j2` its style.
pub const BUILT_IN: [(&str, &str); 6] = [
    (
        "macros.html.j2",
        include_str!("../../templates/macros.html.j2"),
    ),
    ("cv.css.j2", include_str!("../../templates/cv.css.j2")),
    ("cv.html.j2", include_str!("../../templates/cv.html.j2")),
    ("long.html.j2", include_str!("../../templates/long.html.j2")),
    (
        "short.html.j2",
        include_str!("../../templates/short.html.j2"),
    ),
    (
        "resume.html.j2",
        include_str!("../../templates/resume.html.j2"),
    ),
];

/// `text` with HTML's special characters escaped, for text and for
/// attribute values alike: `&`, `<`, `>`, `"` and `'`.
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
    match url.filter(|url| is_href(url)) {
        Some(url) => format!(r#"<a href="{}">{styled}</a>"#, escape(url)),
        // `vitae check` refuses other links; should one get here, it shows
        // as text rather than a link a reader might follow.
        None => styled,
    }
}

/// Whether `url` may be a link's target on a web page: a web or mail
/// address, or a path on the website itself.
fn is_href(url: &str) -> bool {
    link::is_linkable(url) || link::is_site_path(url)
}

/// `rich` as HTML.
#[must_use]
pub fn rich(rich: &Rich) -> String {
    rich.0
        .iter()
        .map(|s| span(&s.text, s.style, s.url.as_deref()))
        .collect()
}

/// The `url` filter: a link target for `href`, which printing then escapes
/// as any value; empty (a link to this page) for anything but a web or
/// mail address or a site path, which `vitae check` refuses before a
/// render could get one.
fn url_filter(value: &str) -> Value {
    Value::from(if is_href(value) { value } else { "" })
}

/// The template environment. Templates are looked up in `overrides` first,
/// then among the built-in ones.
///
/// # Errors
///
/// Returns an error when the syntax configuration is invalid (it is not).
pub fn environment(overrides: Option<PathBuf>) -> Result<Environment<'static>, minijinja::Error> {
    let syntax = SyntaxConfig::builder()
        .trim_blocks(true)
        .lstrip_blocks(true)
        .keep_trailing_newline(true)
        .build()?;
    let markup = Markup {
        syntax,
        auto_escape: AutoEscape::Html,
        escape,
        rich,
        url: url_filter,
        files: &BUILT_IN,
    };
    Ok(markup::environment(markup, overrides))
}

/// The built-in template file `name`, if there is one.
pub(super) fn built_in(name: &str) -> Option<&'static str> {
    markup::find(&BUILT_IN, name)
}

#[cfg(test)]
mod tests;

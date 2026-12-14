//! TeX output: escaping, styled text, and the template environment.
//!
//! Templates use LaTeX-friendly delimiters, since `{{`, `{%` and `{#` all
//! occur in ordinary TeX: `((( value )))`, `((* block *))`, `((= comment =))`.
//! Auto-escaping is on in a TeX mode of its own: every value a template
//! prints is TeX-escaped (the `e`/`escape` filter does the same), except
//! output that is TeX already — macro output, the `rich` filter (styled
//! text) and the `url` filter (link targets). So printing a value, `e` and
//! the built-in filters never let CV text run TeX; `safe` and `tojson` are
//! gone. A template of the user's own is still trusted: it is TeX.

use std::path::PathBuf;

use minijinja::syntax::SyntaxConfig;
use minijinja::value::{Serde, Value};
use minijinja::{AutoEscape, Environment, ErrorKind, UndefinedBehavior};

use crate::fsutil::read_optional;
use crate::link;
use crate::rich::{Rich, Style};

/// The auto-escape mode's name; the formatter does the escaping.
const TEX: &str = "tex";

/// The built-in templates `render` takes, by name; the others in
/// [`BUILT_IN`] are pieces they share.
pub const TEMPLATES: [&str; 3] = ["long", "short", "resume"];

/// The built-in templates, by file name. `cv.tex.j2` is the layout `long`
/// and `short` share; `macros.tex.j2` holds the macros `cv.tex.j2` and
/// `resume.tex.j2` import.
pub const BUILT_IN: [(&str, &str); 5] = [
    (
        "macros.tex.j2",
        include_str!("../../templates/macros.tex.j2"),
    ),
    ("cv.tex.j2", include_str!("../../templates/cv.tex.j2")),
    ("long.tex.j2", include_str!("../../templates/long.tex.j2")),
    ("short.tex.j2", include_str!("../../templates/short.tex.j2")),
    (
        "resume.tex.j2",
        include_str!("../../templates/resume.tex.j2"),
    ),
];

/// `text` with TeX's special characters escaped. Brackets are braced too,
/// so text that starts with `[` is never read as an optional argument (after
/// `\item` or `\\`).
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '[' => out.push_str("{[}"),
            ']' => out.push_str("{]}"),
            _ if crate::latex::push_special(&mut out, c) => {}
            _ => out.push(c),
        }
    }
    out
}

/// The characters a link target keeps as they are: those URLs are made of,
/// less every one TeX reads specially inside `\href{…}`. `%`, `#` and `&`
/// stay and are escaped after.
const URL_KEEPS: &[u8] = b"-._~:/?[]@!$&'()*+,;=%#";

/// A URL made safe inside `\href{…}`: everything but [`URL_KEEPS`] is
/// percent-encoded, then `%`, `#` and `&` are escaped as hyperref reads
/// them (a bare `&` would end the table cell a link sits in, as a news
/// title or the plain header's website does).
/// Braces, backslashes and `^` must never reach TeX here: it reads `^^7d`
/// as a closing brace, which would end the argument early and run what
/// follows, so a link from a web record could read local files into the
/// PDF.
fn escape_url(url: &str) -> String {
    crate::fetch::percent_encode(url, URL_KEEPS)
        .replace('%', r"\%")
        .replace('#', r"\#")
        .replace('&', r"\&")
}

/// Goes before a printed address (a DOI's, say), which TeX breaks almost
/// nowhere: where it would run into the margin, it moves to the next line
/// and leaves this one short (one longer than a line still overflows). At
/// a break the glue after the penalty goes with it; unbroken, the two glues
/// cancel out. The penalty keeps an address that fits where it is, unless
/// that line would be very loose.
const BREAK_BEFORE_ADDRESS: &str = r"\hskip0pt plus 1fil\penalty100\hskip0pt plus -1fil\relax";

/// One span as TeX. Awards use `\award{…}`, which every template defines. A
/// link that shows its own address (a citation's DOI or URL) gets
/// [`BREAK_BEFORE_ADDRESS`] before it.
fn span(text: &str, style: Style, url: Option<&str>) -> String {
    let shown = escape(text);
    let styled = match style {
        Style::Plain => shown,
        Style::Strong => format!(r"\textbf{{{shown}}}"),
        Style::Emph => format!(r"\emph{{{shown}}}"),
        Style::Award => format!(r"\award{{{shown}}}"),
    };
    match url {
        Some(url) if link::is_linkable(url) => {
            let before = if text == url {
                BREAK_BEFORE_ADDRESS
            } else {
                ""
            };
            format!(r"{before}\href{{{}}}{{{styled}}}", escape_url(url))
        }
        // `vitae check` refuses other links; should one get here, it shows
        // as text rather than a link a reader might follow (`run:` launches
        // a program from a PDF).
        _ => styled,
    }
}

/// `rich` as TeX.
#[must_use]
pub fn rich(rich: &Rich) -> String {
    rich.0
        .iter()
        .map(|s| span(&s.text, s.style, s.url.as_deref()))
        .collect()
}

/// The `rich` filter: styled text as TeX. Anything that is not styled text
/// (a plain string, an unknown style) is an error, not silence.
#[expect(
    clippy::needless_pass_by_value,
    reason = "minijinja passes filter arguments by value"
)]
fn rich_filter(value: Serde<Rich>) -> Value {
    Value::from_safe_string(rich(&value))
}

/// The `url` filter: a link target for `\href{…}`; empty (a link to
/// nothing) for anything but a web or mail address, which `vitae check`
/// refuses before a render could get one.
fn url_filter(value: &str) -> Value {
    let target = if link::is_linkable(value) {
        escape_url(value)
    } else {
        String::new()
    };
    Value::from_safe_string(target)
}

/// Prints a value: nothing for none, TeX as is, anything else escaped.
fn formatter(
    out: &mut minijinja::Output<'_>,
    _: &mut minijinja::State<'_, '_>,
    value: &Value,
) -> Result<(), minijinja::Error> {
    if value.is_none() {
        return Ok(());
    }
    let text = if value.is_safe() {
        value.to_string()
    } else {
        escape(&value.to_string())
    };
    std::fmt::Write::write_str(out, &text)
        .map_err(|_| minijinja::Error::new(ErrorKind::WriteFailure, "write failed"))
}

/// The template environment. Templates are looked up in `overrides` first,
/// then among the built-in ones.
///
/// # Errors
///
/// Returns an error when the delimiter configuration is invalid (it is not).
pub fn environment(overrides: Option<PathBuf>) -> Result<Environment<'static>, minijinja::Error> {
    let mut env = Environment::new();
    let syntax = SyntaxConfig::builder()
        .block_delimiters("((*", "*))")
        .variable_delimiters("(((", ")))")
        .comment_delimiters("((=", "=))")
        .trim_blocks(true)
        .lstrip_blocks(true)
        .keep_trailing_newline(true)
        .build()?;
    env.set_syntax(syntax);
    env.set_auto_escape_callback(|_| AutoEscape::Custom(TEX.into()));
    env.set_formatter(formatter);
    env.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    env.add_filter("rich", rich_filter);
    env.add_filter("url", url_filter);
    // Both would print a value unescaped, even in a template of the user's,
    // and so let text from a web record run TeX.
    env.remove_filter("safe");
    env.remove_filter("tojson");
    env.set_loader(move |name| load(overrides.as_ref(), name));
    Ok(env)
}

/// The template `name`: the override in `overrides` if there is one, else
/// the built-in one. An override that exists but cannot be read is an
/// error, never a silent fall-back.
fn load(overrides: Option<&PathBuf>, name: &str) -> Result<Option<String>, minijinja::Error> {
    if let Some(dir) = overrides {
        let found = read_optional(&dir.join(name))
            .map_err(|err| minijinja::Error::new(ErrorKind::InvalidOperation, err.to_string()))?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(built_in(name).map(str::to_owned))
}

/// The built-in template file `name`, if there is one.
pub(super) fn built_in(name: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, text)| *text)
}

#[cfg(test)]
mod tests;

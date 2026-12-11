//! TeX output: escaping, styled text, and the template environment.
//!
//! Templates use LaTeX-friendly delimiters, since `{{`, `{%` and `{#` all
//! occur in ordinary TeX: `((( value )))`, `((* block *))`, `((= comment =))`.
//! Every value a template prints is TeX-escaped unless it was produced as
//! TeX already (the `rich` filter), so CV text can never inject commands.

use std::path::PathBuf;

use minijinja::syntax::SyntaxConfig;
use minijinja::value::Value;
use minijinja::{Environment, ErrorKind};

use crate::rich::{Rich, Style};

/// The built-in templates, by file name.
pub const BUILT_IN: [(&str, &str); 4] = [
    ("cv.tex.j2", include_str!("../../templates/cv.tex.j2")),
    ("long.tex.j2", include_str!("../../templates/long.tex.j2")),
    ("short.tex.j2", include_str!("../../templates/short.tex.j2")),
    (
        "resume.tex.j2",
        include_str!("../../templates/resume.tex.j2"),
    ),
];

/// `text` with TeX's special characters escaped.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// A URL made safe inside `\href{…}`.
fn escape_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        if matches!(c, '%' | '#' | '\\' | '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// One span as TeX. Awards use `\award{…}`, which every template defines.
fn span(text: &str, style: Style, url: Option<&str>) -> String {
    let text = escape(text);
    let styled = match style {
        Style::Plain => text,
        Style::Strong => format!(r"\textbf{{{text}}}"),
        Style::Emph => format!(r"\emph{{{text}}}"),
        Style::Award => format!(r"\award{{{text}}}"),
    };
    match url {
        Some(url) => format!(r"\href{{{}}}{{{styled}}}", escape_url(url)),
        None => styled,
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

/// The `rich` filter: a serialised [`Rich`] (a list of spans) as TeX.
fn rich_filter(value: &Value) -> Result<Value, minijinja::Error> {
    let mut tex = String::new();
    for item in value.try_iter()? {
        let text = item.get_attr("text")?;
        let style = match item.get_attr("style")?.as_str() {
            Some("strong") => Style::Strong,
            Some("emph") => Style::Emph,
            Some("award") => Style::Award,
            _ => Style::Plain,
        };
        let url = item.get_attr("url")?;
        tex.push_str(&span(
            text.as_str().unwrap_or_default(),
            style,
            url.as_str(),
        ));
    }
    Ok(Value::from_safe_string(tex))
}

/// Prints a value: nothing for none/undefined, TeX as is, anything else escaped.
fn formatter(
    out: &mut minijinja::Output<'_>,
    _: &mut minijinja::State<'_, '_>,
    value: &Value,
) -> Result<(), minijinja::Error> {
    if value.is_undefined() || value.is_none() {
        return Ok(());
    }
    let text = if value.is_safe() {
        value.to_string()
    } else {
        escape(&value.to_string())
    };
    out.write_str(&text)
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
    env.set_formatter(formatter);
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Chainable);
    env.add_filter("rich", rich_filter);
    env.set_loader(move |name| load(overrides.as_ref(), name));
    Ok(env)
}

/// The template `name`: the override in `overrides` if there is one, else
/// the built-in one.
fn load(overrides: Option<&PathBuf>, name: &str) -> Result<Option<String>, minijinja::Error> {
    if let Some(dir) = overrides {
        let path = dir.join(name);
        match std::fs::read_to_string(&path) {
            Ok(text) => return Ok(Some(text)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                let message = format!("{}: {err}", path.display());
                return Err(minijinja::Error::new(ErrorKind::TemplateNotFound, message));
            }
        }
    }
    Ok(BUILT_IN
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, text)| (*text).to_owned()))
}

#[cfg(test)]
mod tests;

//! What every template language shares: the minijinja environment, the
//! formatter that escapes every value, the `rich` and `url` filters, and
//! the loader that puts the data folder's templates over the built-in ones.
//! A language ([`super::tex`], [`super::html`]) brings a [`Markup`]: its
//! delimiters, its escaping, its styled text and its link targets.

use std::path::{Component, Path, PathBuf};

use minijinja::syntax::SyntaxConfig;
use minijinja::value::{Serde, Value};
use minijinja::{AutoEscape, Environment, ErrorKind, UndefinedBehavior};

use crate::fsutil::read_optional;
use crate::rich::{Rich, Style};

/// The built-in templates `render` takes in every language, by name; the
/// other built-in files are pieces they share.
pub(super) const TEMPLATES: [&str; 3] = ["long", "short", "resume"];

/// A template language's built-in files: each one's name and text.
pub(super) type BuiltIn = [(&'static str, &'static str)];

/// A template language's own delimiters for blocks, values and comments,
/// when they are not Jinja's.
pub(super) type Delimiters = [(&'static str, &'static str); 3];

/// One styled span in a language: its text, style and link target.
pub(super) type Span = fn(&str, Style, Option<&str>) -> String;

/// What a template language brings to its environment.
pub(super) struct Markup {
    /// Its delimiters for blocks, values and comments, when not Jinja's.
    pub delimiters: Option<Delimiters>,
    /// Its auto-escape mode, which macros and the `e` filter follow; the
    /// formatter escapes every printed value either way.
    pub auto_escape: AutoEscape,
    /// A value made safe to print.
    pub escape: fn(&str) -> String,
    /// One styled span, in the language.
    pub span: Span,
    /// The `url` filter: a link target, or nothing.
    pub url: fn(&str) -> Value,
    /// Its built-in files.
    pub files: &'static BuiltIn,
}

/// The template environment for `markup`. Templates are looked up in each
/// folder of `overrides` in turn, then among the built-in ones. Every value prints
/// escaped unless it is the language already (macro output, `rich`, `url`),
/// whatever a template says (`{% autoescape false %}` included), and `safe`
/// and `tojson`, which would print a value unescaped, are gone: no CV text
/// or web record can write the language. A template of the user's own is
/// still trusted.
///
/// # Errors
///
/// When the delimiters cannot make a syntax (the built-in ones always do).
pub(super) fn environment(
    markup: Markup,
    overrides: Vec<PathBuf>,
) -> Result<Environment<'static>, minijinja::Error> {
    let mut env = Environment::new();
    env.set_syntax(syntax(markup.delimiters)?);
    let mode = markup.auto_escape;
    env.set_auto_escape_callback(move |_| mode.clone());
    let escape = markup.escape;
    env.set_formatter(move |out, _, value| print(out, value, escape));
    env.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    let span = markup.span;
    env.add_filter("rich", move |value: Serde<Rich>| {
        Value::from_safe_string(rich(&value, span))
    });
    env.add_filter("url", markup.url);
    env.remove_filter("safe");
    env.remove_filter("tojson");
    let files = markup.files;
    env.set_loader(move |name| load(&overrides, name, files));
    Ok(env)
}

/// The syntax of a language with `delimiters` (Jinja's when `None`): block
/// tags on lines of their own leave no blank lines, and a template keeps
/// its final newline.
fn syntax(delimiters: Option<Delimiters>) -> Result<SyntaxConfig, minijinja::Error> {
    let mut builder = SyntaxConfig::builder();
    builder
        .trim_blocks(true)
        .lstrip_blocks(true)
        .keep_trailing_newline(true);
    if let Some([block, variable, comment]) = delimiters {
        builder
            .block_delimiters(block.0, block.1)
            .variable_delimiters(variable.0, variable.1)
            .comment_delimiters(comment.0, comment.1);
    }
    builder.build()
}

/// `rich` in a language: each span as `span` writes it.
pub(super) fn rich(rich: &Rich, span: Span) -> String {
    rich.0
        .iter()
        .map(|s| span(&s.text, s.style, s.url.as_deref()))
        .collect()
}

/// Prints a value: nothing for none, the language as is, anything else
/// escaped with `escape`.
fn print(
    out: &mut minijinja::Output<'_>,
    value: &Value,
    escape: fn(&str) -> String,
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

/// The built-in file `name` among `files`, if there is one.
pub(super) fn find(files: &'static BuiltIn, name: &str) -> Option<&'static str> {
    files
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, text)| *text)
}

/// The template `name`: the first override among the folders `overrides`
/// has, else the built-in one among `files`. An override that exists but
/// cannot be read is an error, never a silent fall-back; so is a name that
/// leaves the templates folder (`../private.yml`, an absolute path), which
/// an include in a template from elsewhere might try.
fn load(
    overrides: &[PathBuf],
    name: &str,
    files: &'static BuiltIn,
) -> Result<Option<String>, minijinja::Error> {
    let inside = !name.is_empty()
        && Path::new(name)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if !inside {
        let message = format!("`{name}` is not a template name: it leaves the templates folder");
        return Err(minijinja::Error::new(ErrorKind::InvalidOperation, message));
    }
    for dir in overrides {
        let found = read_optional(&dir.join(name))
            .map_err(|err| minijinja::Error::new(ErrorKind::InvalidOperation, err.to_string()))?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(find(files, name).map(str::to_owned))
}

#[cfg(test)]
mod tests;

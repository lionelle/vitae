//! Markdown output: escaping, styled text, and the template environment.
//!
//! Templates use Jinja's own delimiters (`{{ value }}`, `{% block %}`),
//! which Markdown never uses. Every value a template prints is escaped so
//! that it reads as the text it is in `CommonMark` and GitHub's Markdown,
//! in the original Markdown (`markdown_strict`, PHP Markdown) and in the
//! extensions Pandoc, Python-Markdown (`MkDocs`) and kramdown (Jekyll) add:
//! it never starts a list (fancy or example lists included), a heading, a
//! quote, a code block or an admonition, and never makes a link (a bare
//! web address, `www.`, an email address or a mention included), emphasis,
//! raw HTML, a table cell, a citation or an attribute list. Only macro output
//! and the `rich` filter (styled text) print as Markdown, and the `url`
//! filter lets only a web or mail address through, percent-encoded so it
//! cannot end its link early (an `&` in it still reads as an entity, which
//! cannot change where it leads). Some readers still change the text
//! itself: smart quotes and dashes, `:smile:` emoji, GitHub's math from
//! `$…$` and its task box from `[ ]`; and kramdown and Python-Markdown,
//! which take fewer backslash escapes, show the backslash before some
//! characters (`^`, `~`, `|`, `$`), though never markup.
//! What the languages share (the environment, the formatter, the loader)
//! is in `render/markup.rs`.

use std::path::PathBuf;

use minijinja::value::Value;
use minijinja::{AutoEscape, Environment};

use super::markup::{self, Markup};

use crate::link;
use crate::rich::{Rich, Style};

/// The auto-escape mode's name: macros mark their output as Markdown
/// already, so it is not escaped twice.
const MARKDOWN: &str = "markdown";

/// The characters a value escapes with a backslash wherever they are, each
/// of which could start markup: code, emphasis, a link, a heading, a table
/// cell, strikethrough or subscript, math, superscript, an attribute list;
/// and the backslash itself. Some characters are written otherwise
/// ([`push_escaped`]): `<` and `>` as entities (the original Markdown takes
/// no `\<`), `@` with a word joiner after it, an `&` as `&amp;` where it
/// starts an entity.
const SPECIAL: [char; 13] = [
    '\\', '`', '*', '_', '[', ']', '#', '|', '~', '$', '^', '{', '}',
];

/// What follows an `@`, unseen: a word joiner, which keeps every reader
/// (GitHub's own included, which links even `\@`) from reading an email
/// address, a mention or a citation there.
const AFTER_AT: char = '\u{2060}';

/// The characters that start a block when they come first on a line (a
/// list, a setext heading's underline, a definition, an admonition), so a
/// value escapes them only at its start.
const LEADING: [char; 5] = ['-', '+', '=', ':', '!'];

/// The letters of Roman numerals, which Pandoc's lists count with (`iv.`).
const ROMAN: &str = "ivxlcdmIVXLCDM";

/// The no-break spaces a value keeps: Markdown reads them as text, never as
/// indentation.
const NO_BREAK: [char; 3] = ['\u{a0}', '\u{2007}', '\u{202f}'];

/// What a link target keeps as is; anything else is percent-encoded, so
/// `(`, `)`, `<`, `>`, `[`, `]`, a space or a backslash never ends the link
/// or starts markup.
const URL_KEEPS: &[u8] = b"-._~:/?@!$&'*+,;=%#";

/// The built-in templates, by file name. `cv.md.j2` is the document every
/// form shares (the document holds only what its form shows), and
/// `macros.md.j2` holds its macros.
pub const BUILT_IN: [(&str, &str); 5] = [
    ("macros.md.j2", include_str!("../../templates/macros.md.j2")),
    ("cv.md.j2", include_str!("../../templates/cv.md.j2")),
    ("long.md.j2", include_str!("../../templates/long.md.j2")),
    ("short.md.j2", include_str!("../../templates/short.md.j2")),
    ("resume.md.j2", include_str!("../../templates/resume.md.j2")),
];

/// `text` as Markdown that reads as that text: every character that could
/// start markup anywhere written so it cannot (a backslash before most;
/// `<`, `>` and an entity's `&` as entities; a word joiner after `@`), and a
/// backslash before what would start a block at its start: a `-`, `+`,
/// `=`, `:` or `!`, the `.` or `)` that ends a list's number or letter
/// (`1.`, `2)`, `a)`, `iv.`, `١.`), or the `(` of one in parentheses
/// (`(1)`, `(a)`, `(@)`). Line breaks, tabs and runs of spaces become one
/// space, so a value stays on its line and never indents a code block;
/// no-break spaces are kept.
#[must_use]
pub fn escape(text: &str) -> String {
    let chars = spaced(text);
    let mut out = String::with_capacity(text.len());
    for i in 0..chars.len() {
        push_escaped(&mut out, &chars, i);
    }
    escape_start(out)
}

/// Writes the character at `i` of `chars` to `out` as Markdown that reads
/// as it: `<`, `>` and an `&` that starts an entity as entities, a `:`
/// after `]` as one (kramdown would read a link definition), `@` with
/// [`AFTER_AT`], a backslash before a [`SPECIAL`] character, before what
/// would make a bare link, and before a `(` or `)` after a backslash
/// (`MultiMarkdown`'s math).
fn push_escaped(out: &mut String, chars: &[char], i: usize) {
    let Some(&c) = chars.get(i) else {
        return;
    };
    let after = |s: char| i.checked_sub(1).and_then(|j| chars.get(j)) == Some(&s);
    match c {
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '&' if starts_entity(chars, i) => out.push_str("&amp;"),
        ':' if after(']') => out.push_str("&#58;"),
        '@' => out.extend(['@', AFTER_AT]),
        _ => {
            let math = matches!(c, '(' | ')') && after('\\');
            if SPECIAL.contains(&c) || makes_a_link(chars, i) || math {
                out.push('\\');
            }
            out.push(c);
        }
    }
}

/// Whether the `&` at `i` starts what a reader takes for an entity
/// (`&amp;`, `&#91;`, `&#x5B;`): it is then written `&amp;`, which every
/// reader shows as `&`. Any other `&` is text as it is, and stays so.
fn starts_entity(chars: &[char], i: usize) -> bool {
    let rest = chars.get(i + 1..).unwrap_or_default();
    let body = rest.strip_prefix(&['#'][..]).unwrap_or(rest);
    let run = body
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    run > 0 && body.get(run) == Some(&';')
}

/// The characters of `text`, each run of whitespace (but no-break spaces)
/// as one space.
fn spaced(text: &str) -> Vec<char> {
    let mut chars: Vec<char> = Vec::with_capacity(text.len());
    for c in text.chars() {
        let breaking = c.is_whitespace() && !NO_BREAK.contains(&c);
        if !breaking {
            chars.push(c);
        } else if chars.last() != Some(&' ') {
            chars.push(' ');
        }
    }
    chars
}

/// Whether the character at `i` would let a reader that links bare
/// addresses make one: a `:` between a letter or digit and more text
/// (`https://`, `javascript:`), or the `.` of `www.` starting a word.
fn makes_a_link(chars: &[char], i: usize) -> bool {
    let at = |j: usize| chars.get(j).copied();
    match at(i) {
        Some(':') => {
            let after_word = i
                .checked_sub(1)
                .and_then(at)
                .is_some_and(|c| c.is_ascii_alphanumeric());
            after_word && at(i + 1).is_some_and(|c| !c.is_whitespace())
        }
        Some('.') if i >= 3 => {
            let www = chars
                .get(i - 3..i)
                .is_some_and(|w| w.iter().all(|c| c.eq_ignore_ascii_case(&'w')));
            let word_start = i
                .checked_sub(4)
                .and_then(at)
                .is_none_or(|c| !c.is_alphanumeric());
            www && word_start
        }
        _ => false,
    }
}

/// `text` with what would start a block at its start (after a space)
/// escaped: a [`LEADING`] character, the `(` of a list's number or letter
/// in parentheses, or the `.` or `)` after one.
fn escape_start(mut text: String) -> String {
    let start = text.len() - text.trim_start().len();
    let rest = text.get(start..).unwrap_or_default();
    let in_parentheses = rest
        .strip_prefix('(')
        .is_some_and(|inner| inner.starts_with('@') || list_marker_end(inner).is_some());
    let at = if rest.starts_with(LEADING) || in_parentheses {
        Some(start)
    } else {
        list_marker_end(rest).map(|end| start + end)
    };
    if let Some(at) = at {
        text.insert(at, '\\');
    }
    text
}

/// Where the `.` or `)` that ends a list's number or letter is in `text`,
/// when `text` starts with one: digits of any script (`12.`, `3)`, `１.`),
/// or a letter or a Roman numeral (`a)`, `iv.`) with a space or nothing
/// after it (so `Ph.D.` is no list).
fn list_marker_end(text: &str) -> Option<usize> {
    let run = text.len() - text.trim_start_matches(char::is_alphanumeric).len();
    let word = text.get(..run).unwrap_or_default();
    let after = text.get(run..).unwrap_or_default();
    if word.is_empty() || !after.starts_with(['.', ')']) {
        return None;
    }
    let numbered = word.chars().all(char::is_numeric);
    let lettered = word.chars().count() == 1 || word.chars().all(|c| ROMAN.contains(c));
    let ends = after
        .get(1..)
        .is_none_or(|rest| rest.is_empty() || rest.starts_with(' '));
    (numbered || (lettered && ends)).then_some(run)
}

/// One span as Markdown: `**bold**` for strong text and awards, `*italic*`
/// for emphasis, with the spaces at its edges kept outside the markers
/// (`** x**` is no emphasis); `[text](target)` for a link.
fn span(text: &str, style: Style, url: Option<&str>) -> String {
    let marker = match style {
        Style::Plain => "",
        Style::Strong | Style::Award => "**",
        Style::Emph => "*",
    };
    let core = text.trim();
    let styled = if core.is_empty() || marker.is_empty() {
        escape(text)
    } else {
        let lead = if text.starts_with(char::is_whitespace) {
            " "
        } else {
            ""
        };
        let trail = if text.ends_with(char::is_whitespace) {
            " "
        } else {
            ""
        };
        format!("{lead}{marker}{}{marker}{trail}", escape(core))
    };
    match url.and_then(target) {
        Some(target) => format!("[{styled}]({target})"),
        // `vitae check` refuses other links; should one get here, it shows
        // as text rather than a link a reader might follow.
        None => styled,
    }
}

/// `rich` as Markdown.
#[must_use]
pub fn rich(rich: &Rich) -> String {
    markup::rich(rich, span)
}

/// A link target for `url`: a web or mail address ([`link::is_linkable`];
/// a path on a website means nothing in a file), percent-encoded so
/// nothing in it ends the link; `None` for anything else.
fn target(url: &str) -> Option<String> {
    link::is_linkable(url).then(|| link::percent_encode(url, URL_KEEPS))
}

/// The `url` filter: a link target, Markdown already; empty for anything
/// but a web or mail address, which `vitae check` refuses before a render
/// could get one.
fn url_filter(value: &str) -> Value {
    Value::from_safe_string(target(value).unwrap_or_default())
}

/// The template environment. Templates are looked up in `overrides` first,
/// then among the built-in ones.
///
/// # Errors
///
/// Returns an error when the syntax configuration is invalid (it is not).
pub fn environment(overrides: Option<PathBuf>) -> Result<Environment<'static>, minijinja::Error> {
    let markup = Markup {
        delimiters: None,
        auto_escape: AutoEscape::Custom(MARKDOWN.into()),
        escape,
        span,
        url: url_filter,
        files: &BUILT_IN,
    };
    markup::environment(markup, overrides.into_iter().collect())
}

#[cfg(test)]
mod tests;

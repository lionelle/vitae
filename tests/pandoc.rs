//! The Markdown a render writes, read by Pandoc: no value of the CV may
//! become markup in Pandoc's own Markdown, `commonmark_x`, GitHub's
//! (`gfm`), the original Markdown (`markdown_strict`), PHP Markdown Extra
//! or `MultiMarkdown`, nor a bare link where Pandoc links bare addresses.
//! Ignored by default (it needs `pandoc`); run it with
//!
//! ```text
//! memcap cargo test --all-features --test pandoc -- --ignored
//! ```

use std::path::Path;
use std::process::Command;

use serde_json::Value;

mod common;

/// Text that is markup in some Markdown reader, if a value printed it raw.
const HOSTILE: &str = "Group {#x .c onclick=alert(1)} (555) 010 a) x iv. y (@) z @doe99 \
                       www.evil.example https://evil.example/x javascript:alert(1) \
                       ada@evil.example <b>x</b> <img src=x onerror=alert(1)//> \
                       $m$ ^s^ ~s~ [l](javascript:x) [d]: https://e.x \\(m\\) :smile";

/// The Pandoc readers to try.
const READERS: [&str; 7] = [
    "markdown",
    "commonmark_x",
    "gfm",
    "markdown+autolink_bare_uris",
    "markdown_strict",
    "markdown_phpextra",
    "markdown_mmd",
];

/// Element kinds that no value may make.
const FORBIDDEN: [&str; 11] = [
    "OrderedList",
    "Cite",
    "RawInline",
    "RawBlock",
    "Code",
    "CodeBlock",
    "Math",
    "Table",
    "Superscript",
    "Subscript",
    "Strikeout",
];

/// A copy of the academic sample with `HOSTILE` in a service group, a
/// position's title and the phone number, rendered as long Markdown with
/// contact details; returns the file's text.
fn hostile_markdown() -> String {
    let dir = common::sample("academic");
    let data = dir.path();
    let quoted = format!("'{HOSTILE}'");
    replace(data, "service.yml", "Riverside State University", &quoted);
    replace(
        data,
        "employment.yml",
        "Associate Professor of Computer Science",
        &quoted,
    );
    std::fs::write(data.join("private.yml"), format!("phone: {quoted}\n")).unwrap();
    let out = data.join("rendered");
    let out_dir = out.to_str().unwrap();
    let args = [
        "render",
        "long",
        "--format",
        "md",
        "--contact",
        "--out",
        out_dir,
    ];
    common::succeed(data, &args);
    std::fs::read_to_string(out.join("maya-okafor-long-contact.md")).unwrap()
}

/// Replaces the first `from` in the data file `file` with `to`.
fn replace(data: &Path, file: &str, from: &str, to: &str) {
    let path = data.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{file} has no {from}");
    std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
}

/// `markdown` read by Pandoc's `reader`, as its JSON tree.
fn pandoc(reader: &str, markdown: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("cv.md");
    std::fs::write(&input, markdown).unwrap();
    let out = Command::new("pandoc")
        .args(["-f", reader, "-t", "json"])
        .arg(&input)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Every problem in `node`: a forbidden element, a link that is no web or
/// mail address, or an element with classes or attributes.
fn problems(node: &Value, found: &mut Vec<String>) {
    match node {
        Value::Array(items) => items.iter().for_each(|item| problems(item, found)),
        Value::Object(fields) => {
            if let Some(kind) = fields.get("t").and_then(Value::as_str) {
                check(kind, fields.get("c"), found);
            }
            fields.values().for_each(|value| problems(value, found));
        }
        _ => {}
    }
}

/// The problem with one element of `kind` and contents `c`, if any.
fn check(kind: &str, c: Option<&Value>, found: &mut Vec<String>) {
    if FORBIDDEN.contains(&kind) {
        found.push(kind.to_owned());
    }
    let attr = match kind {
        "Header" => c.and_then(|c| c.get(1)),
        "Span" | "Div" | "Link" | "Image" => c.and_then(|c| c.get(0)),
        _ => None,
    };
    if let Some(attr) = attr {
        let marked = [1, 2]
            .iter()
            .any(|i| attr.get(i).is_some_and(|v| v != &Value::Array(vec![])));
        if marked {
            found.push(format!("{kind} with attributes {attr}"));
        }
    }
    if kind == "Link" {
        let target = c
            .and_then(|c| c.get(2))
            .and_then(|t| t.get(0))
            .and_then(Value::as_str);
        let target = target.unwrap_or_default();
        if !vitae::link::is_linkable(target) {
            found.push(format!("a link to {target}"));
        }
    }
}

#[test]
#[ignore = "needs pandoc"]
fn test_pandoc_reads_no_value_as_markup() {
    let markdown = hostile_markdown();
    for reader in READERS {
        let mut found = Vec::new();
        problems(&pandoc(reader, &markdown), &mut found);
        assert!(found.is_empty(), "{reader}: {found:?}\n{markdown}");
    }
}

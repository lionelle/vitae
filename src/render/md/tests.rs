//! Tests for Markdown output: every value reads as its own text in a
//! `CommonMark` reader, styled text and links come out as Markdown.

use pulldown_cmark::{Event, Parser, Tag};

use super::*;

/// Values that would be markup if printed as they are.
const HOSTILE: [&str; 50] = [
    "*a*",
    "_a_",
    "**b**",
    "[x](javascript:alert(1))",
    "<script>alert(1)</script>",
    "# h",
    "1. x",
    "2) y",
    "- x",
    "+ x",
    "* x",
    "> q",
    "`c`",
    "```",
    "~~~",
    "&amp;",
    "&#91;",
    "a|b",
    "~~s~~",
    "$x$",
    "x^2^",
    "H~2~O",
    "line\nbreak",
    "tab\there",
    "    indented",
    "---",
    "===",
    "[^1]",
    "[[wiki]]",
    "![img](https://x.example/i.png)",
    "<https://example.com>",
    "\\*",
    "trailing \\",
    ": definition",
    "a  b",
    "Ph.D. in C++ (2006-2008)",
    "Group {#id .c onclick=alert(1)}",
    "(555) 010-0142",
    "a) x",
    "iv. x",
    "(@) x",
    "@doe99",
    "www.example.com",
    "https://example.com/x",
    "javascript:alert(1)",
    "ada@evil.example",
    "a\r\nb",
    "a\u{2028}b",
    "\u{200b}1. x",
    "B. Smith",
];

/// The text of `markdown` as a reader sees it, and the elements it opens:
/// fails on anything else (HTML, code, math, a rule, a footnote).
fn read(markdown: &str) -> (String, Vec<String>) {
    let mut text = String::new();
    let mut opened = Vec::new();
    for event in Parser::new_ext(markdown, crate::testing::every_markdown_extension()) {
        match event {
            Event::Text(part) => text.push_str(&part),
            Event::Start(tag) => opened.push(name(&tag)),
            Event::End(_) => {}
            other => panic!("{markdown:?} made {other:?}"),
        }
    }
    (text, opened)
}

/// A tag's kind, without its contents.
fn name(tag: &Tag<'_>) -> String {
    let debug = format!("{tag:?}");
    debug
        .split(['(', ' ', '{'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// `text` as a reader shows it: without the unseen word joiner after an
/// `@`, every run of whitespace as one space, trimmed.
fn collapsed(text: &str) -> String {
    let seen = text.replace(AFTER_AT, "");
    seen.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn test_escape_reads_as_its_text_on_a_line_of_its_own() {
    for value in HOSTILE {
        let markdown = format!("# Name\n\n{}\n", escape(value));
        let (text, opened) = read(&markdown);
        assert_eq!(opened, ["Heading", "Paragraph"], "{value:?}: {markdown:?}");
        assert_eq!(
            collapsed(&text),
            format!("Name{}", collapsed(value)),
            "{value:?}"
        );
    }
}

#[test]
fn test_escape_reads_as_its_text_in_a_list_item_and_a_link() {
    for value in HOSTILE {
        let item = format!("- {}\n", escape(value));
        let (text, opened) = read(&item);
        assert_eq!(opened, ["List", "Item"], "{value:?}: {item:?}");
        assert_eq!(collapsed(&text), collapsed(value), "{value:?}");
        let link = format!("[{}](https://example.com)\n", escape(value));
        let (text, opened) = read(&link);
        assert_eq!(opened, ["Paragraph", "Link"], "{value:?}: {link:?}");
        assert_eq!(collapsed(&text), collapsed(value), "{value:?}");
    }
}

/// Values and how they escape: ordinary text unchanged, and only what
/// would be markup escaped.
const READABLE: [(&str, &str); 35] = [
    ("Ph.D. in Computer Science", "Ph.D. in Computer Science"),
    ("C++ & Rust", "C++ & Rust"),
    (
        "&amp; &#91; &#x5B; &T;",
        r"&amp;amp; &amp;\#91; &amp;\#x5B; &amp;T;",
    ),
    ("AT&T, R&D; a & b", "AT&T, R&amp;D; a & b"),
    ("2006-2008", "2006-2008"),
    ("2006. A year", r"2006\. A year"),
    ("1. Intro", r"1\. Intro"),
    ("- x", r"\- x"),
    (" -x", r" \-x"),
    ("a\n\n  b", "a b"),
    ("Fall 2025; Spring 2026", "Fall 2025; Spring 2026"),
    ("$2,000 (NSF)", r"\$2,000 (NSF)"),
    ("(555) 010", r"\(555) 010"),
    ("(iv) x", r"\(iv) x"),
    ("(@) x", "\\(@\u{2060}) x"),
    ("(Community) Coding Club", "(Community) Coding Club"),
    ("(2006 – 2008)", "(2006 – 2008)"),
    ("a) x", r"a\) x"),
    ("iv. x", r"iv\. x"),
    ("B. Smith", r"B\. Smith"),
    ("Bob. Smith", "Bob. Smith"),
    ("Ph.D.", "Ph.D."),
    ("@doe99", "@\u{2060}doe99"),
    ("<b>x</b>", "&lt;b&gt;x&lt;/b&gt;"),
    ("!!! danger", r"\!!! danger"),
    ("١. x", r"١\. x"),
    ("[a]: b", r"\[a\]&#58; b"),
    (r"\(x\)", r"\\\(x\\\)"),
    ("{.c}", r"\{.c\}"),
    ("https://x.org", r"https\://x.org"),
    ("javascript:x", r"javascript\:x"),
    ("www.x.org", r"www\.x.org"),
    ("awww.x.org", "awww.x.org"),
    ("Dissertation: x", "Dissertation: x"),
    ("a\u{a0}b", "a\u{a0}b"),
];

#[test]
fn test_escape_leaves_ordinary_text_readable() {
    for (value, want) in READABLE {
        assert_eq!(escape(value), want, "{value:?}");
    }
}

#[test]
fn test_span_styles_keep_edge_spaces_outside_the_markers() {
    let cases = [
        ("Ada", Style::Strong, "**Ada**"),
        (" Ada, ", Style::Strong, " **Ada,** "),
        ("Venue", Style::Emph, "*Venue*"),
        ("Best Paper", Style::Award, "**Best Paper**"),
        ("a *b*", Style::Plain, r"a \*b\*"),
        (" ", Style::Strong, " "),
        ("", Style::Emph, ""),
    ];
    for (text, style, want) in cases {
        assert_eq!(span(text, style, None), want, "{text:?}");
    }
}

#[test]
fn test_span_links_only_web_and_mail_addresses() {
    let link = |url| span("Docs", Style::Plain, Some(url));
    assert_eq!(
        link("https://example.com/a"),
        "[Docs](https://example.com/a)"
    );
    assert_eq!(
        link("mailto:ada@example.com"),
        "[Docs](mailto:ada@example.com)"
    );
    assert_eq!(link("javascript:alert(1)"), "Docs");
    assert_eq!(
        link("/projects/"),
        "Docs",
        "a site path means nothing in a file"
    );
    let strong = span("Ada", Style::Strong, Some("https://ada.example.com"));
    assert_eq!(strong, "[**Ada**](https://ada.example.com)");
}

#[test]
fn test_url_filter_percent_encodes_what_would_end_the_link() {
    let url = |value: &str| url_filter(value).to_string();
    assert_eq!(
        url("https://example.com/a(b)[c]"),
        "https://example.com/a%28b%29%5Bc%5D"
    );
    assert_eq!(url("https://example.com/a b"), "", "vitae check refuses it");
    assert_eq!(
        url("https://example.com/?q=1&r=2#top"),
        "https://example.com/?q=1&r=2#top"
    );
    assert_eq!(url("javascript:alert(1)"), "");
    assert_eq!(url("/site/path/"), "");
    assert!(url_filter("https://example.com").is_safe());
}

#[test]
fn test_rich_reads_as_styled_text_with_links() {
    let mut citation = Rich::default();
    citation
        .award("Best Paper")
        .plain(". ")
        .strong("Ada Example")
        .plain(" and Lee [Co]author. 2025. ")
        .emph("Proc. *SIGCSE*")
        .plain(". ")
        .link("doi:10.1/x_y", "https://doi.org/10.1/x_y");
    let markdown = format!("- {}\n", rich(&citation));
    let (text, opened) = read(&markdown);
    assert_eq!(
        opened,
        ["List", "Item", "Strong", "Strong", "Emphasis", "Link"]
    );
    assert_eq!(text, citation.to_plain());
}

#[test]
fn test_environment_escapes_values_and_keeps_macro_output() {
    let mut env = environment(None).unwrap();
    env.add_template(
        "t.md.j2",
        "{% macro b(x) %}**{{ x }}**{% endmacro %}{{ b(v) }} {{ v }} {{ u | url }}",
    )
    .unwrap();
    let out = env
        .get_template("t.md.j2")
        .unwrap()
        .render(minijinja::context! { v => "*x*", u => "https://example.com/(a)" })
        .unwrap();
    assert_eq!(out, r"**\*x\*** \*x\* https://example.com/%28a%29");
}

#[test]
fn test_escape_gives_a_heading_no_attributes() {
    for value in HOSTILE {
        let markdown = format!("## {}\n", escape(value));
        for event in Parser::new_ext(&markdown, crate::testing::every_markdown_extension()) {
            if let Event::Start(Tag::Heading {
                id, classes, attrs, ..
            }) = event
            {
                let none = id.is_none() && classes.is_empty() && attrs.is_empty();
                assert!(none, "{value:?}: {markdown:?}");
            }
        }
    }
}

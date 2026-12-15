//! Markdown pages to HTML (`CommonMark`, with tables, footnotes,
//! strikethrough, task lists, heading ids and typographic quotes).
//!
//! A page is trusted, like a template, so HTML written in it passes
//! through. The CV values its template printed are not: HTML-escaping
//! them stops HTML, but not Markdown, so a title that reads
//! `[x](javascript:…)` would be a link and one ending `{onclick=…}` would
//! give a heading an attribute. So a link or image whose target is not one
//! [`link::is_page_link`] allows keeps its text and loses its link, and a
//! heading keeps only an id and classes.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

use crate::link;

/// `markdown` as HTML.
#[must_use]
pub fn to_html(markdown: &str) -> String {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_SMART_PUNCTUATION;
    let mut kept = Vec::new();
    let events = Parser::new_ext(markdown, options).filter_map(|event| safe(event, &mut kept));
    let mut out = String::with_capacity(markdown.len() * 3 / 2);
    html::push_html(&mut out, events);
    out
}

/// `event`, made safe: `None` drops it. `kept` holds, for each link or image
/// open, whether its start was kept, so its end goes the same way.
fn safe<'a>(event: Event<'a>, kept: &mut Vec<bool>) -> Option<Event<'a>> {
    match event {
        Event::Start(Tag::Link { ref dest_url, .. } | Tag::Image { ref dest_url, .. }) => {
            let keep = link::is_page_link(dest_url);
            kept.push(keep);
            keep.then_some(event)
        }
        Event::End(TagEnd::Link | TagEnd::Image) => kept.pop().unwrap_or(true).then_some(event),
        Event::Start(Tag::Heading {
            level, id, classes, ..
        }) => Some(Event::Start(Tag::Heading {
            level,
            id,
            classes,
            attrs: Vec::new(),
        })),
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_html_common_mark_and_extensions() {
        let html =
            to_html("# Hi {#top .big}\n\nA *b* \"c\" [d](/d/) [e](#top)\n\n| x |\n|---|\n| 1 |\n");
        assert!(
            html.contains(r#"<h1 id="top" class="big">Hi</h1>"#),
            "{html}"
        );
        assert!(
            html.contains("A <em>b</em> “c” <a href=\"/d/\">d</a> <a href=\"#top\">e</a>"),
            "{html}"
        );
        assert!(html.contains("<table>"), "{html}");
    }

    #[test]
    fn test_to_html_keeps_raw_html_and_escapes_text() {
        assert_eq!(
            to_html("<div class=\"x\">\n\nhi\n\n</div>\n"),
            "<div class=\"x\">\n<p>hi</p>\n</div>\n"
        );
        assert_eq!(to_html("a &lt; b"), "<p>a &lt; b</p>\n");
        assert_eq!(to_html(""), "");
    }

    #[test]
    fn test_to_html_drops_unsafe_links_and_heading_attributes() {
        let html = to_html(
            "[x](javascript:alert(1)) [y](data:text/html,z) [ok](https://a.org/)\n\n\
             ![pic](javascript:x)\n\n## Title {onmouseover=alert(1) #t}\n",
        );
        assert!(
            !html.contains("href=\"javascript") && !html.contains("src=\"javascript"),
            "{html}"
        );
        assert!(
            !html.contains("href=\"data:") && !html.contains("onmouseover"),
            "{html}"
        );
        assert!(
            html.contains("<p>x y <a href=\"https://a.org/\">ok</a></p>"),
            "{html}"
        );
        assert!(
            html.contains("<p>pic</p>"),
            "an image that goes keeps its alt text: {html}"
        );
        assert!(html.contains(r#"<h2 id="t">Title</h2>"#), "{html}");
    }
}

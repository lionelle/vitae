//! What a link may be, wherever one ends up: in a PDF, a Markdown file, or
//! on the website that shows the export. Any scheme but the web's could run
//! something when clicked (`run:` launches a program from a PDF,
//! `javascript:` runs script on a page), and a few characters a URL never
//! holds raw (RFC 3986 encodes them) mean something to TeX (`^^5c` is a
//! backslash), to HTML (`"` ends an attribute) or to Markdown (`)` ends a
//! link).

use std::fmt::Write as _;

/// The scheme of an email link.
pub const MAILTO: &str = "mailto:";

/// `text` with every byte except ASCII letters, digits and `keep`
/// percent-encoded: a query value, a DOI, or a link target in TeX or
/// Markdown.
pub(crate) fn percent_encode(text: &str, keep: &[u8]) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || keep.contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Whether `c` is one a URL never holds raw but TeX, HTML or Markdown reads
/// specially: whitespace, a control character, `"`, `<`, `>`, `\`, `^`, a
/// backtick, `{`, `|` or `}`.
#[must_use]
pub fn is_unsafe_in_url(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}')
}

/// Whether `url` is a web address: `http://` or `https://` (in any case),
/// then something, with no character [`is_unsafe_in_url`].
#[must_use]
pub fn is_web_address(url: &str) -> bool {
    after_scheme(url).is_some_and(|rest| !rest.is_empty()) && is_clean(url)
}

/// What follows `url`'s `https://` or `http://` (in any case), or `None`
/// when it starts with neither.
#[must_use]
pub fn after_scheme(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    let web = ["https", "http"]
        .iter()
        .any(|web| scheme.eq_ignore_ascii_case(web));
    web.then_some(rest)
}

/// Whether `url` is a path on the website itself: `/`, but not `//` (which
/// names another host), and no character [`is_unsafe_in_url`] (a browser
/// reads `\` as `/`).
#[must_use]
pub fn is_site_path(url: &str) -> bool {
    url.starts_with('/') && !url.starts_with("//") && is_clean(url)
}

/// Whether `url` may be a link in a CV: a web address, or `mailto:` and an
/// address.
#[must_use]
pub fn is_linkable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let mail = lower
        .strip_prefix(MAILTO)
        .is_some_and(|to| to.contains('@'));
    is_web_address(url) || (mail && is_clean(url))
}

/// Whether `url` may be a link on a web page vitae writes: a web or mail
/// address ([`is_linkable`]), or a path on the site itself ([`is_site_path`]).
#[must_use]
pub fn is_web_link(url: &str) -> bool {
    is_linkable(url) || is_site_path(url)
}

/// Whether `url` may be a link in a page of the user's own: a web link
/// ([`is_web_link`]), or an address relative to the page with no scheme and
/// no host (`notes.html`, `#top`, `?q=1`). Never `javascript:`, `data:` or
/// another scheme, which a value printed into a Markdown page could
/// otherwise make a link of, and never `//host`.
#[must_use]
pub fn is_page_link(url: &str) -> bool {
    if is_web_link(url) {
        return true;
    }
    let head = url.split(['/', '?', '#']).next().unwrap_or_default();
    !url.starts_with("//") && !head.contains(':') && is_clean(url)
}

/// Whether `url` holds no character [`is_unsafe_in_url`].
fn is_clean(url: &str) -> bool {
    !url.chars().any(is_unsafe_in_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_after_scheme_any_case_only_http_and_https() {
        assert_eq!(after_scheme("https://a.org/x"), Some("a.org/x"));
        assert_eq!(after_scheme("HtTp://a.org"), Some("a.org"));
        assert_eq!(after_scheme("https://a://b"), Some("a://b"), "the first");
        for none in ["ftp://a.org", "a.org", "mailto:a@b.org", "https:/a.org", ""] {
            assert_eq!(after_scheme(none), None, "{none}");
        }
    }

    #[test]
    fn test_is_web_address_takes_http_and_https_with_nothing_unsafe() {
        for good in [
            "https://a.org",
            "HTTP://a.org/x?y=1",
            "https://a.org/%7Bx%7D",
        ] {
            assert!(is_web_address(good), "{good}");
        }
        let bad = [
            "",
            "https://",
            "javascript:alert(1)",
            "run:/usr/bin/true",
            "file:///etc/passwd",
            "www.a.org",
            "https://a .org",
            "/teaching/",
            "https://a.org/^^5cinput",
            "https://a.org/\"x",
            "https://a.org/{x}",
            "https://a.org/a\\b",
        ];
        for url in bad {
            assert!(!is_web_address(url), "{url}");
        }
    }

    #[test]
    fn test_is_site_path_stays_on_the_site() {
        assert!(is_site_path("/teaching/") && is_site_path("/"));
        let bad = [
            "//evil.example",
            "/\\evil.example",
            "teaching/",
            "/a b",
            "javascript:x",
            "/a^^5c",
        ];
        for url in bad {
            assert!(!is_site_path(url), "{url}");
        }
    }

    #[test]
    fn test_is_linkable_takes_web_and_mail_addresses() {
        for good in ["https://a.org", "mailto:ada@example.org", "MAILTO:a@b"] {
            assert!(is_linkable(good), "{good}");
        }
        for bad in [
            "mailto:",
            "mailto:nobody",
            "mailto:a@b c",
            "run:x",
            "/teaching/",
        ] {
            assert!(!is_linkable(bad), "{bad}");
        }
    }

    #[test]
    fn test_is_web_link_and_is_page_link() {
        for url in ["https://a.org/x", "mailto:a@b.org", "/research/"] {
            assert!(is_web_link(url) && is_page_link(url), "{url}");
        }
        for url in ["notes.html", "#top", "?q=1", "a/b/", "", "../up/"] {
            assert!(!is_web_link(url) || url.is_empty(), "{url}");
            assert!(is_page_link(url), "{url}");
        }
        let bad = [
            "javascript:alert(1)",
            "JaVaScRiPt:x",
            "data:text/html,x",
            "vbscript:x",
            "//evil.example/",
            "\\evil.example",
            " javascript:x",
            "java\tscript:x",
        ];
        for url in bad {
            assert!(!is_page_link(url), "{url}");
        }
    }
}

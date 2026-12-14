//! TeX's special characters, shared by the CV templates (`render::tex`) and
//! the BibTeX writer (`model::bib`), which both have to write text TeX will
//! read back literally.

/// Pushes `c` escaped for TeX onto `out` and returns `true` when `c` is one
/// of TeX's special characters; returns `false` (pushing nothing) otherwise.
pub(crate) fn push_special(out: &mut String, c: char) -> bool {
    match c {
        '\\' => out.push_str(r"\textbackslash{}"),
        '~' => out.push_str(r"\textasciitilde{}"),
        '^' => out.push_str(r"\textasciicircum{}"),
        '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
            out.push('\\');
            out.push(c);
        }
        // A newline or tab is a space; a blank line would end the paragraph
        // (and break a link's argument). Other control characters are
        // dropped: TeX refuses DEL, and a terminal obeys ESC.
        _ if c.is_whitespace() && c.is_control() => out.push(' '),
        _ if c.is_control() => {}
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with every special character escaped, others kept.
    fn escaped(text: &str) -> String {
        let mut out = String::new();
        for c in text.chars() {
            if !push_special(&mut out, c) {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn test_push_special_spaces_line_breaks_and_drops_other_controls() {
        assert_eq!(escaped("a\nb\r\nc\td\u{c}e"), "a b  c d e");
        assert_eq!(escaped("a\u{1b}[31mb\u{7f}c\u{85}d"), "a[31mbc d");
    }

    #[test]
    fn test_push_special_escapes_every_special_and_nothing_else() {
        assert_eq!(
            escaped(r"\~^&%$#_{}"),
            r"\textbackslash{}\textasciitilde{}\textasciicircum{}\&\%\$\#\_\{\}"
        );
        assert_eq!(escaped("plain ü – [x]"), "plain ü – [x]");
    }
}

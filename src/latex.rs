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
    fn test_push_special_escapes_every_special_and_nothing_else() {
        assert_eq!(
            escaped(r"\~^&%$#_{}"),
            r"\textbackslash{}\textasciitilde{}\textasciicircum{}\&\%\$\#\_\{\}"
        );
        assert_eq!(escaped("plain ü – [x]"), "plain ü – [x]");
    }
}

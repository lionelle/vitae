//! Writing `.bib` text one entry at a time. A new entry is appended, and a
//! changed one replaces only its own text, so the rest of the file
//! (comments, layout, entries vitae never touched) stays as it was.

use std::fmt::Write as _;
use std::ops::Range;

use biblatex::{RawBibliography, RawEntry};

use crate::date::Date;

/// The citation key a new entry has until the key scheme gives it one.
pub const NEW_KEY: &str = "new";

/// Fields BibTeX keeps verbatim: written unescaped, and read back as is.
const VERBATIM: [&str; 7] = ["doi", "eprint", "file", "pdf", "uri", "url", "urlraw"];

/// One `.bib` entry to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BibEntry {
    /// The entry type, without `@` (`inproceedings`).
    pub entry_type: String,
    /// The citation key.
    pub key: String,
    /// Fields in the order to write them, each value as BibTeX source
    /// (`{T \& U}`, `2024`, `mar`).
    pub fields: Vec<(String, String)>,
}

impl BibEntry {
    /// An entry with no fields yet.
    #[must_use]
    pub fn new(entry_type: &str, key: &str) -> Self {
        Self {
            entry_type: entry_type.to_owned(),
            key: key.to_owned(),
            fields: Vec::new(),
        }
    }

    /// The entry `raw`, parsed from `src`, with its values kept exactly as
    /// written.
    #[must_use]
    pub fn from_raw(src: &str, raw: &RawEntry<'_>) -> Self {
        let fields = raw.fields.iter().map(|pair| {
            let value = src.get(pair.value.span.clone()).unwrap_or_default();
            (pair.key.v.to_owned(), value.trim().to_owned())
        });
        Self {
            entry_type: raw.kind.v.to_owned(),
            key: raw.key.v.to_owned(),
            fields: fields.collect(),
        }
    }

    /// Adds a field of plain text (escaped here), unless it is blank.
    pub fn push(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if !value.trim().is_empty() {
            self.fields.push((name.to_owned(), braced(name, &value)));
        }
    }

    /// Adds a field when there is a value.
    pub fn push_opt(&mut self, name: &str, value: Option<impl Into<String>>) {
        if let Some(value) = value {
            self.push(name, value);
        }
    }

    /// Sets the field `name` (in any case) to plain text: in place when it
    /// is there, last when it is not. Blank text removes it.
    pub fn set(&mut self, name: &str, value: &str) {
        if value.trim().is_empty() {
            self.remove(name);
            return;
        }
        let existing = self
            .fields
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name));
        match existing {
            Some(field) => field.1 = braced(name, value),
            None => self.push(name, value),
        }
    }

    /// Removes the field `name` (in any case); returns whether it was there.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.fields.len();
        self.fields.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.fields.len() < before
    }

    /// The field `name` (in any case) as BibTeX source.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        let field = self
            .fields
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name));
        field.map(|(_, value)| value.as_str())
    }

    /// Adds `date` as `year` (and `month`), or as `date` for a full day.
    pub fn push_date(&mut self, date: Date) {
        match date {
            Date::Day { .. } => self.push("date", date.to_string()),
            Date::Month { year, month } | Date::Named { year, month, .. } => {
                self.push("year", year.to_string());
                self.push("month", month.to_string());
            }
            other => self.push("year", other.year().to_string()),
        }
    }

    /// The entry as BibTeX text, fields aligned, ending in a newline.
    #[must_use]
    pub fn to_bibtex(&self) -> String {
        let width = self.fields.iter().map(|(name, _)| name.len()).max();
        let width = width.unwrap_or(0);
        let mut out = format!("@{}{{{},\n", self.entry_type, self.key);
        for (name, value) in &self.fields {
            let _ = writeln!(out, "  {name:<width$} = {value},");
        }
        out.push_str("}\n");
        out
    }
}

/// Plain `value` escaped for the field `name`, in braces.
fn braced(name: &str, value: &str) -> String {
    let verbatim = VERBATIM.iter().any(|v| v.eq_ignore_ascii_case(name));
    let escaped = if verbatim {
        escape_verbatim(value)
    } else {
        escape(value)
    };
    format!("{{{escaped}}}")
}

/// Escapes plain text for a BibTeX field so it reads back unchanged.
/// Dashes are written as TeX ligatures (`–` is `--`), with `{}` between
/// runs so two typed hyphens stay two hyphens.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '-' | '–' | '—' => push_dash(&mut out, c),
            _ if crate::latex::push_special(&mut out, c) => {}
            _ => out.push(c),
        }
    }
    out
}

/// Writes a hyphen or dash as its TeX ligature, separated from a dash
/// before it so the two do not merge.
fn push_dash(out: &mut String, dash: char) {
    if out.ends_with('-') {
        out.push_str("{}");
    }
    out.push_str(match dash {
        '–' => "--",
        '—' => "---",
        _ => "-",
    });
}

/// Escapes a verbatim field (URL, DOI): only braces, which would otherwise
/// unbalance the entry.
fn escape_verbatim(text: &str) -> String {
    text.replace('{', r"\{").replace('}', r"\}")
}

/// Where an entry is in a `.bib` text, and what it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// The entry's bytes, from `@` to its closing brace.
    pub range: Range<usize>,
    /// The entry, its values as written.
    pub entry: BibEntry,
}

/// Finds the entry whose key is `key` in `src`.
///
/// # Errors
///
/// A message when `src` cannot be parsed.
pub fn locate(src: &str, key: &str) -> Result<Option<Located>, String> {
    let raw = RawBibliography::parse(src).map_err(|err| err.kind.to_string())?;
    let Some(found) = raw.entries.iter().find(|e| e.v.key.v == key) else {
        return Ok(None);
    };
    // The parsed span stops at the closing brace; take the brace too.
    let rest = src.get(found.span.end..).unwrap_or_default();
    let end = rest
        .find('}')
        .map_or(src.len(), |at| found.span.end + at + 1);
    Ok(Some(Located {
        range: found.span.start..end,
        entry: BibEntry::from_raw(src, &found.v),
    }))
}

/// `src` with the bytes in `range` replaced by the entry text `text`.
#[must_use]
pub fn splice(src: &str, range: Range<usize>, text: &str) -> String {
    let before = src.get(..range.start).unwrap_or_default();
    let after = src.get(range.end..).unwrap_or_default();
    format!("{before}{}{after}", text.trim_end())
}

/// `src` with the entry text `text` added at the end, after a blank line.
#[must_use]
pub fn append(src: &str, text: &str) -> String {
    let body = src.trim_end();
    if body.is_empty() {
        text.to_owned()
    } else {
        format!("{body}\n\n{text}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `.bib` text with a comment and two entries, one hand-formatted.
    const SRC: &str = "% My papers\n@article{a2020x,\n  title = \"First\",\n  month = mar,\n  YEAR = 2020\n}\n\n@misc{b2021y, title={Second}, year={2021}}\n";

    #[test]
    fn test_locate_finds_entry_span_and_raw_values() {
        let found = locate(SRC, "a2020x").unwrap().unwrap();
        assert!(SRC[found.range.clone()].starts_with("@article{a2020x"));
        assert!(SRC[found.range.clone()].ends_with("2020\n}"));
        let fields = [("title", "\"First\""), ("month", "mar"), ("YEAR", "2020")];
        let expected: Vec<(String, String)> = fields
            .iter()
            .map(|(n, v)| ((*n).into(), (*v).into()))
            .collect();
        assert_eq!(found.entry.fields, expected);
        let last = locate(SRC, "b2021y").unwrap().unwrap();
        assert_eq!(
            &SRC[last.range],
            "@misc{b2021y, title={Second}, year={2021}}"
        );
        assert_eq!(locate(SRC, "nope").unwrap(), None);
        assert!(locate("@misc{x, title={", "x").is_err());
    }

    #[test]
    fn test_locate_skips_strings_comments_and_prefix_keys() {
        let src = "@string{acm = {ACM}}\n@comment{a}\n@preamble{\"x\"}\n\
                   @misc{ab, title={Longer}}\n@misc{a, title={Short}, note=\"a } in quotes\"}";
        let found = locate(src, "a").unwrap().unwrap();
        assert_eq!(
            &src[found.range.clone()],
            "@misc{a, title={Short}, note=\"a } in quotes\"}"
        );
        let longer = locate(src, "ab").unwrap().unwrap();
        assert!(src[longer.range].starts_with("@misc{ab,"));
        assert_eq!(locate(src, "acm").unwrap(), None);
    }

    #[test]
    fn test_splice_replaces_only_the_entry() {
        let found = locate(SRC, "b2021y").unwrap().unwrap();
        let mut entry = found.entry;
        entry.set("note", "Added");
        let text = splice(SRC, found.range, &entry.to_bibtex());
        assert!(text.starts_with("% My papers\n@article{a2020x,\n  title = \"First\","));
        assert!(text.ends_with("  note  = {Added},\n}\n"), "{text}");
        assert_eq!(RawBibliography::parse(&text).unwrap().entries.len(), 2);
    }

    #[test]
    fn test_set_get_and_remove_ignore_case() {
        let mut entry = locate(SRC, "a2020x").unwrap().unwrap().entry;
        entry.set("year", "2021");
        assert_eq!(entry.get("Year"), Some("{2021}"));
        assert_eq!(entry.fields.len(), 3);
        entry.set("url", "https://x.org/{a}");
        assert_eq!(entry.get("url"), Some(r"{https://x.org/\{a\}}"));
        entry.set("title", "  ");
        assert_eq!(entry.get("title"), None);
        assert!(entry.remove("MONTH"));
        assert!(!entry.remove("month"));
    }

    #[test]
    fn test_append_separates_with_blank_line() {
        assert_eq!(append("", "@misc{x}\n"), "@misc{x}\n");
        assert_eq!(append("@a{y}\n\n\n", "@misc{x}\n"), "@a{y}\n\n@misc{x}\n");
    }

    #[test]
    fn test_push_date_forms() {
        let cases = [
            ("2020-05-04", vec![("date", "{2020-05-04}")]),
            ("2020-05", vec![("year", "{2020}"), ("month", "{5}")]),
            ("May 2020", vec![("year", "{2020}"), ("month", "{5}")]),
            ("2020", vec![("year", "{2020}")]),
            ("Fall 2020", vec![("year", "{2020}")]),
        ];
        for (date, expected) in cases {
            let mut entry = BibEntry::new("misc", "k");
            entry.push_date(Date::parse(date).unwrap());
            let fields: Vec<(&str, &str)> = entry
                .fields
                .iter()
                .map(|(n, v)| (n.as_str(), v.as_str()))
                .collect();
            assert_eq!(fields, expected, "{date}");
        }
    }
}

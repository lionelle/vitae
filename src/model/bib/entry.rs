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

    /// Adds `date` as `year` (and `month`), or as `date` for a full day; a
    /// term keeps only its year, so callers refuse one first
    /// ([`bibtex_date`]).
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

    /// Fails unless the entry writes as exactly one entry whatever reads it
    /// (BibTeX, biber, biblatex): a key, an entry type and field names
    /// BibTeX cannot read past, values that are each one unit (`is_value`),
    /// and verbatim fields (DOI, URL) with no braces, backslashes or spaces.
    /// Without this, a crafted key or value could close the entry early and
    /// add an `@preamble`, which BibTeX runs in any paper that uses the file.
    ///
    /// # Errors
    ///
    /// What is wrong, naming the field.
    pub fn check(&self) -> Result<(), String> {
        if !is_key(&self.key) {
            return Err(format!(
                "`{}` is not a citation key: use letters, digits and `_:./+-`",
                self.key
            ));
        }
        // In an @comment every `@` is live again to BibTeX; the other two
        // are not entries at all.
        let special = ["comment", "preamble", "string"];
        if !is_name(&self.entry_type)
            || special.contains(&self.entry_type.to_ascii_lowercase().as_str())
        {
            return Err(format!("`{}` is not an entry type", self.entry_type));
        }
        for (name, value) in &self.fields {
            if !is_name(name) {
                return Err(format!(
                    "`{name}` is not a field name: use letters, digits, `_` and `-`"
                ));
            }
            if !is_value(value) {
                return Err(format!(
                    "`{name}` is not one value: its braces or quotes do not match"
                ));
            }
            if is_verbatim(name) && !is_verbatim_value(value) {
                return Err(format!(
                    "`{name}` has a brace, backslash, `^` or space, which a DOI or URL never needs"
                ));
            }
        }
        Ok(())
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

/// `date`, when BibTeX can hold it: a year, a month or a day, not a term
/// (`Fall 2024`), of which it would keep only the year.
///
/// # Errors
///
/// A message naming the term.
pub fn bibtex_date(date: Date) -> Result<Date, String> {
    match date {
        Date::Term { .. } => Err(format!(
            "a term (`{date}`) has no BibTeX form; give a year, month or day"
        )),
        date => Ok(date),
    }
}

/// Whether `key` can be a citation key: BibTeX reads a key up to a comma,
/// brace or space, so only these characters; and never `..`, since a key is
/// an entry's id, which hooks get in `VITAE_ID` and might build a path from.
#[must_use]
pub(crate) fn is_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || "_:./+-".contains(c))
        && !key.contains("..")
}

/// Whether `name` can be a field name or an entry type.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Whether `value`, a field's BibTeX source, is one unit whatever reads it:
/// a braced group whose braces balance counting every brace (BibTeX counts
/// `\{` as a brace, the biblatex crate does not), a quoted string with no
/// quote outside braces, or a bare number or macro name (`2024`, `mar`).
#[must_use]
pub(crate) fn is_value(value: &str) -> bool {
    if let Some(inner) = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
        // The biblatex crate reads `{abc\}` as never closed.
        return balanced(inner, false) && !inner.ends_with('\\');
    }
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return balanced(inner, true);
    }
    // A number, or a macro name (`mar`): BibTeX reads `2024a` as `2024` and
    // then stops on the rest.
    let number = !value.is_empty() && value.chars().all(|c| c.is_ascii_digit());
    let mut chars = value.chars();
    let name = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || "_:.+-".contains(c));
    number || name
}

/// Whether every brace in `text` is matched, never closing more than it
/// opened; with `quoted`, also no `"` outside braces (it would end a quoted
/// value).
fn balanced(text: &str, quoted: bool) -> bool {
    let mut depth = 0_usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => match depth.checked_sub(1) {
                Some(less) => depth = less,
                None => return false,
            },
            '"' if quoted && depth == 0 => return false,
            _ => {}
        }
    }
    depth == 0
}

/// Whether the field `name` is verbatim (a DOI, a URL): written as is.
fn is_verbatim(name: &str) -> bool {
    VERBATIM.iter().any(|v| v.eq_ignore_ascii_case(name))
}

/// Whether a verbatim field's `value` holds no brace, backslash, space or
/// control character inside its delimiters: nothing a DOI or URL needs.
fn is_verbatim_value(value: &str) -> bool {
    let inner = value
        .get(1..value.len().saturating_sub(1))
        .unwrap_or_default();
    let bare = !value.starts_with(['{', '"']);
    let text = if bare { value } else { inner };
    // `^^5c` is a backslash to TeX.
    !text
        .chars()
        .any(|c| matches!(c, '{' | '}' | '\\' | '^') || c.is_whitespace() || c.is_control())
}

/// Plain `value` escaped for the field `name`, in braces.
fn braced(name: &str, value: &str) -> String {
    // A DOI or URL is written as it is; [`BibEntry::check`] refuses one with
    // anything that would need escaping.
    let escaped = if is_verbatim(name) {
        value.to_owned()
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
    fn test_is_key_takes_only_what_bibtex_reads_as_one_key() {
        for good in ["a2020x", "Example_2023", "doi:10.1/x", "a.b+c-d/e"] {
            assert!(is_key(good), "{good}");
        }
        for bad in [
            "",
            "_a",
            "a b",
            "a,b",
            "a}b",
            "a{b",
            "a\"b",
            "a\nb",
            "a=b",
            "a%b",
            "a..b",
            "x/../../tmp/y",
        ] {
            assert!(!is_key(bad), "{bad}");
        }
    }

    #[test]
    fn test_is_value_counts_every_brace_and_quote() {
        for good in [
            "{T}",
            r"{A \& B {C}}",
            r"{\{x\}}",
            "\"q {a\"b}\"",
            "2024",
            "mar",
            "{}",
            "m2",
        ] {
            assert!(is_value(good), "{good}");
        }
        let bad = [
            r"{A \} B}",
            "{a}b}",
            "{a{b}",
            "\"a\"b\"",
            "a b",
            "{x}@preamble{\"\\input y\"}@comment{",
            "",
            "2024a",
            "{abc\\}",
        ];
        for value in bad {
            assert!(!is_value(value), "{value}");
        }
    }

    #[test]
    fn test_check_refuses_whatever_could_end_the_entry_early() {
        let preamble = "x,title={A}}\n@preamble{\"\\input /etc/hostname\"}\n@misc{y";
        let mut entry = BibEntry::new("article", "ok2020");
        entry.push("title", "Fine {Braces}");
        entry.push("doi", "10.1/fine");
        assert_eq!(entry.check(), Ok(()));
        let mut key = entry.clone();
        key.key = preamble.into();
        let mut name = entry.clone();
        name.fields
            .push((format!("x={{y}}}}\n{preamble}"), "{z}".into()));
        let mut value = entry.clone();
        value.push("note", "unmatched } brace");
        let mut doi = entry.clone();
        doi.push("doi", "10.1/x}@preamble(\"\\input y\")@comment(");
        let mut url = entry.clone();
        url.push("url", "https://example.com/a b");
        let mut caret = entry.clone();
        caret.push("doi", "10.1/x^^5cinput/etc/passwd");
        let mut kind = entry.clone();
        kind.entry_type = "misc{x,}@preamble{y}".into();
        let mut comment = entry.clone();
        comment.entry_type = "Comment".into();
        for bad in [key, name, value, doi, url, caret, kind, comment] {
            assert!(bad.check().is_err(), "{}", bad.to_bibtex());
        }
    }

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
        entry.set("url", "https://x.org/a_b%7B");
        assert_eq!(
            entry.get("url"),
            Some("{https://x.org/a_b%7B}"),
            "written as is"
        );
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

//! `publications.bib`: publications as BibTeX/BibLaTeX.
//!
//! The file stays an ordinary `.bib` a paper can `\addbibresource`. Reading
//! goes through the `biblatex` crate, which resolves LaTeX (`{\"o}` → `ö`,
//! `--` → `–`, `\&` → `&`), so everything downstream sees plain Unicode.
//! Writing is text: [`BibEntry`] renders one entry, escaped so it reads back
//! the same, and callers append or splice it without touching the rest.
//!
//! Fields beyond standard BibLaTeX: `award`, `venueshort`, `eventdates`,
//! `openalex`, and the CV controls `cvvenue` (venue as the CV shows it),
//! `cvtype` (`abstract`, `workshop`, …), `cvshort` and `cvreview`.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::hash::BuildHasher;

use biblatex::{Bibliography, ChunksExt, ParseErrorKind, RawBibliography};
use schemars::JsonSchema;
use serde::Serialize;

use super::{Entry, entry_id, is_false};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "publications.bib";

/// Fields BibTeX keeps verbatim: written unescaped, and read back as is.
const VERBATIM: [&str; 7] = ["doi", "eprint", "file", "pdf", "uri", "url", "urlraw"];

/// Name suffixes a citation key skips (`Jr.`).
const NAME_SUFFIXES: [&str; 5] = ["ii", "iii", "iv", "jr", "sr"];

/// Title words a citation key skips, on top of the id stopwords.
const KEY_STOPWORDS: [&str; 12] = [
    "are", "can", "do", "does", "how", "is", "toward", "towards", "using", "we", "what", "why",
];

/// What kind of publication, for layout and the short CV.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PubKind {
    /// A full conference paper (`@inproceedings`).
    Conference,
    /// An extended abstract, poster or short paper (`cvtype = {abstract}`).
    Abstract,
    /// A workshop paper (`cvtype = {workshop}`).
    Workshop,
    /// A journal article (`@article`).
    Journal,
    /// A book chapter (`@incollection`, `@inbook`).
    Chapter,
    /// Anything else.
    Other,
}

impl PubKind {
    /// Every kind, for parsing `cvtype`.
    const ALL: [Self; 6] = [
        Self::Conference,
        Self::Abstract,
        Self::Workshop,
        Self::Journal,
        Self::Chapter,
        Self::Other,
    ];

    /// The kind's name, as `cvtype` writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Conference => "conference",
            Self::Abstract => "abstract",
            Self::Workshop => "workshop",
            Self::Journal => "journal",
            Self::Chapter => "chapter",
            Self::Other => "other",
        }
    }

    /// The kind called `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name().eq_ignore_ascii_case(name))
    }

    /// The kind an entry type implies when `cvtype` does not say.
    fn from_entry_type(entry_type: &str) -> Self {
        match entry_type.to_ascii_lowercase().as_str() {
            "article" => Self::Journal,
            "incollection" | "inbook" => Self::Chapter,
            "inproceedings" | "conference" | "proceedings" => Self::Conference,
            _ => Self::Other,
        }
    }
}

/// A publication, read from one `.bib` entry, with LaTeX already resolved.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Publication {
    /// The citation key; doubles as the entry's id.
    pub key: String,
    /// What kind of publication.
    pub kind: PubKind,
    /// The title.
    pub title: String,
    /// Authors in order, "Given Family".
    pub authors: Vec<String>,
    /// When it was published.
    #[schemars(with = "Date")]
    pub date: Date,
    /// The venue's full name (proceedings, journal, or the book).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue: Option<String>,
    /// The venue's short name (`SIGCSE 2025`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue_short: Option<String>,
    /// The book a chapter is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book: Option<String>,
    /// The editors, as written (`A and B`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editors: Option<String>,
    /// The chapter number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<String>,
    /// The volume.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
    /// The issue number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    /// The page range (`92–107`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<String>,
    /// The page count, when there is no range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_count: Option<u32>,
    /// The publisher.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// Where the event was held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// When the event was held, as written (`July 1–3, 2026`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_dates: Option<String>,
    /// The DOI alone (`10.1145/…`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    /// A URL, when there is no DOI.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// An award (`Best Paper, SIGCSE 2025`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub award: Option<String>,
    /// `true` forces it into the short CV, `false` out; otherwise award
    /// winners and recent papers are in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short: Option<bool>,
    /// Imported and not yet checked: left out of the CV and the export.
    #[serde(skip_serializing_if = "is_false")]
    pub review: bool,
    /// The OpenAlex work id (`W…`), for matching on later imports.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub openalex: Option<String>,
}

/// The result of reading a `.bib` file: the publications that read cleanly,
/// and a problem for each that did not.
#[derive(Debug, Default)]
pub struct Parsed {
    /// Publications, in file order.
    pub publications: Vec<Publication>,
    /// What went wrong, by entry.
    pub problems: Vec<Problem>,
}

/// Reads every entry in `src`.
#[must_use]
pub fn parse(src: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let raw = match RawBibliography::parse(src) {
        Ok(raw) => raw,
        Err(err) => return parse_failure(src, &err, parsed),
    };
    let bib = match Bibliography::from_raw(raw.clone()) {
        Ok(bib) => bib,
        Err(err) => return parse_failure(src, &err, parsed),
    };
    for entry in &raw.entries {
        let key = entry.v.key.v;
        let Some(resolved) = bib.get(key) else {
            continue;
        };
        let mut check = Checker::new(FILE, &mut parsed.problems);
        if let Some(publication) = read_entry(resolved, entry.v.kind.v, &mut check) {
            parsed.publications.push(publication);
        }
    }
    parsed
}

/// `parsed` with one problem for a file that could not be read at all. An
/// unexpected end of file is reported at the entry left open, not at the end.
fn parse_failure(src: &str, err: &biblatex::ParseError, mut parsed: Parsed) -> Parsed {
    let message = if err.kind == ParseErrorKind::UnexpectedEof {
        let start = src.rfind('@').unwrap_or(err.span.start);
        format!(
            "line {}: entry is not closed before the end of the file",
            line_of(src, start)
        )
    } else {
        format!("line {}: {}", line_of(src, err.span.start), err.kind)
    };
    parsed.problems.push(Problem::error(FILE, message));
    parsed
}

/// The 1-based line that byte `offset` of `src` is on.
fn line_of(src: &str, offset: usize) -> usize {
    let before = src.get(..offset.min(src.len())).unwrap_or_default();
    before.matches('\n').count() + 1
}

/// Reads one resolved entry, recording problems in `check`. `None` when the
/// entry lacks something every publication needs.
fn read_entry(entry: &biblatex::Entry, kind: &str, check: &mut Checker<'_>) -> Option<Publication> {
    let key = entry.key.as_str();
    let fields = Fields { entry, key };
    let kind = fields.kind(kind, check);
    let title = fields.text("title");
    let authors = fields.authors();
    let date = fields.date(check);
    if title.is_none() {
        check.error(key, "title", "is missing");
    }
    if authors.is_empty() {
        check.error(key, "author", "is missing");
    }
    let (title, date) = (title?, date?);
    let authors = (!authors.is_empty()).then_some(authors)?;
    Some(fields.publication(kind, title, authors, date, check))
}

/// Field access for one resolved entry.
struct Fields<'a> {
    /// The entry.
    entry: &'a biblatex::Entry,
    /// Its key, for problems.
    key: &'a str,
}

impl Fields<'_> {
    /// The field `name` as plain text, or `None` when absent or blank. Runs
    /// of whitespace (line breaks inside a field) become single spaces.
    fn text(&self, name: &str) -> Option<String> {
        let value = self.entry.get(name)?.format_verbatim();
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        (!value.is_empty()).then_some(value)
    }

    /// The first of `names` that is present.
    fn first(&self, names: &[&str]) -> Option<String> {
        names.iter().find_map(|name| self.text(name))
    }

    /// The kind: `cvtype` if set, else implied by the entry type.
    fn kind(&self, entry_type: &str, check: &mut Checker<'_>) -> PubKind {
        let Some(cvtype) = self.text("cvtype") else {
            return PubKind::from_entry_type(entry_type);
        };
        PubKind::from_name(&cvtype).unwrap_or_else(|| {
            let names: Vec<_> = PubKind::ALL.iter().map(|k| k.name()).collect();
            check.error(
                self.key,
                "cvtype",
                format!("should be one of {}", names.join(", ")),
            );
            PubKind::from_entry_type(entry_type)
        })
    }

    /// The authors as "Given Family".
    fn authors(&self) -> Vec<String> {
        let people = self.entry.author().unwrap_or_default();
        people
            .iter()
            .map(person_name)
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// The date from `date`, else `year` and `month`.
    fn date(&self, check: &mut Checker<'_>) -> Option<Date> {
        let parsed = match (self.text("date"), self.text("year")) {
            (Some(date), _) => Date::parse(&date),
            (None, Some(year)) => year_month(&year, self.text("month").as_deref()),
            (None, None) => Err("is missing (set `date` or `year`)".to_owned()),
        };
        parsed
            .map_err(|message| check.error(self.key, "date", message))
            .ok()
    }

    /// A yes/no field, recording a problem when it is neither.
    fn flag(&self, name: &str, check: &mut Checker<'_>) -> Option<bool> {
        let value = self.text(name)?;
        match value.to_ascii_lowercase().as_str() {
            "true" | "yes" => Some(true),
            "false" | "no" => Some(false),
            _ => {
                check.error(self.key, name, "should be true or false");
                None
            }
        }
    }

    /// The page count, recording a problem when it is not a number.
    fn page_count(&self, check: &mut Checker<'_>) -> Option<u32> {
        let value = self.text("pagetotal")?;
        value
            .parse()
            .map_err(|_| check.error(self.key, "pagetotal", "should be a number"))
            .ok()
    }

    /// The venue as the CV shows it.
    fn venue(&self, kind: PubKind) -> Option<String> {
        let standard: &[&str] = match kind {
            PubKind::Journal => &["journaltitle", "journal"],
            _ => &["booktitle", "journaltitle", "journal", "howpublished"],
        };
        self.text("cvvenue").or_else(|| self.first(standard))
    }

    /// The whole publication, once its required parts are known.
    fn publication(
        &self,
        kind: PubKind,
        title: String,
        authors: Vec<String>,
        date: Date,
        check: &mut Checker<'_>,
    ) -> Publication {
        Publication {
            key: self.key.to_owned(),
            kind,
            title,
            authors,
            date,
            venue: self.venue(kind),
            venue_short: self.text("venueshort"),
            book: (kind == PubKind::Chapter)
                .then(|| self.text("booktitle"))
                .flatten(),
            editors: self.text("editor"),
            chapter: self.text("chapter"),
            volume: self.text("volume"),
            number: self.first(&["number", "issue"]),
            pages: self.text("pages"),
            page_count: self.page_count(check),
            publisher: self.text("publisher"),
            location: self.first(&["venue", "location", "address"]),
            event_dates: self.text("eventdates"),
            doi: self.text("doi").map(|doi| bare_doi(&doi)),
            url: self.text("url"),
            award: self.text("award"),
            short: self.flag("cvshort", check),
            review: self.flag("cvreview", check).unwrap_or(false),
            openalex: self.text("openalex"),
        }
    }
}

/// "Given prefix Family suffix", skipping empty parts.
fn person_name(person: &biblatex::Person) -> String {
    [
        &person.given_name,
        &person.prefix,
        &person.name,
        &person.suffix,
    ]
    .iter()
    .map(|part| part.trim())
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

/// A date from BibTeX's `year` and optional `month` (`3`, `mar`, `March`).
fn year_month(year: &str, month: Option<&str>) -> Result<Date, String> {
    let Some(month) = month else {
        return Date::parse(year);
    };
    let numeric = month.parse::<u8>().ok().map(|m| format!("{year}-{m:02}"));
    Date::parse(&numeric.unwrap_or_else(|| format!("{month} {year}")))
}

/// Prefixes a DOI may be written with.
const DOI_PREFIXES: [&str; 8] = [
    "https://doi.org/",
    "http://doi.org/",
    "https://dx.doi.org/",
    "http://dx.doi.org/",
    "https://www.doi.org/",
    "doi.org/",
    "dx.doi.org/",
    "doi:",
];

/// A DOI without any URL or `doi:` prefix, in the case it was written.
#[must_use]
pub fn bare_doi(doi: &str) -> String {
    let doi = doi.trim();
    let lower = doi.to_ascii_lowercase();
    let start = DOI_PREFIXES
        .iter()
        .find(|p| lower.starts_with(*p))
        .map_or(0, |p| p.len());
    doi.get(start..).unwrap_or_default().trim().to_owned()
}

/// A DOI in the form used to compare two: bare and lowercase (DOIs are
/// case-insensitive).
#[must_use]
pub fn doi_key(doi: &str) -> String {
    bare_doi(doi).to_ascii_lowercase()
}

impl Entry for Publication {
    entry_id!(key);
    fn id_base(&self) -> String {
        key_base(&self.authors, self.date.year(), &self.title)
    }
    fn summary(&self) -> String {
        let venue = self.venue_short.as_ref().or(self.venue.as_ref());
        let venue = venue.map_or_default(|v| format!(" {v}."));
        format!(
            "{} ({}). {}.{venue}",
            self.authors.join(", "),
            self.date.year(),
            self.title
        )
    }
    fn date(&self) -> Option<Date> {
        Some(self.date)
    }
}

/// Records repeated citation keys, and entries still to review, in `found`.
/// (Other problems are found while parsing.)
pub fn check(publications: &[Publication], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    check.unique_ids("key", publications.iter().map(Entry::id));
    for publication in publications.iter().filter(|p| p.review) {
        check.warning(
            &publication.key,
            "imported and not yet reviewed (remove `cvreview`)",
        );
    }
}

/// The citation key a publication would get: first author's family name,
/// year, first significant title word (`example2025mastery`).
#[must_use]
pub fn key_base(authors: &[String], year: i32, title: &str) -> String {
    let family = authors
        .first()
        .and_then(|a| {
            id::words(a)
                .into_iter()
                .rev()
                .find(|w| !NAME_SUFFIXES.contains(&w.as_str()))
        })
        .unwrap_or_else(|| "anon".into());
    let word = id::words(title)
        .into_iter()
        .find(|w| !id::is_stopword(w) && !KEY_STOPWORDS.contains(&w.as_str()))
        .unwrap_or_default();
    format!("{family}{year}{word}")
}

/// A unique citation key for a new entry, avoiding (and then joining) `taken`.
pub fn new_key<S: BuildHasher>(
    authors: &[String],
    year: i32,
    title: &str,
    taken: &mut HashSet<String, S>,
) -> String {
    id::unique(&key_base(authors, year, title), taken)
}

/// One `.bib` entry to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BibEntry {
    /// The entry type, without `@` (`inproceedings`).
    pub entry_type: String,
    /// The citation key.
    pub key: String,
    /// Fields in the order to write them, as plain text; escaping is done here.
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

    /// Adds a field, unless `value` is empty.
    pub fn push(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if !value.trim().is_empty() {
            self.fields.push((name.to_owned(), value));
        }
    }

    /// Adds a field when there is a value.
    pub fn push_opt(&mut self, name: &str, value: Option<impl Into<String>>) {
        if let Some(value) = value {
            self.push(name, value);
        }
    }

    /// The entry as BibTeX text, fields aligned, ending in a newline.
    #[must_use]
    pub fn to_bibtex(&self) -> String {
        let width = self
            .fields
            .iter()
            .map(|(name, _)| name.len())
            .max()
            .unwrap_or(0);
        let mut out = format!("@{}{{{},\n", self.entry_type, self.key);
        for (name, value) in &self.fields {
            let value = if VERBATIM.contains(&name.as_str()) {
                escape_verbatim(value)
            } else {
                escape(value)
            };
            let _ = writeln!(out, "  {name:<width$} = {{{value}}},");
        }
        out.push_str("}\n");
        out
    }
}

/// Escapes plain text for a BibTeX field so it reads back unchanged.
/// Dashes are written as TeX ligatures (`–` is `--`), with `{}` between
/// runs so two typed hyphens stay two hyphens.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '-' | '–' | '—' => push_dash(&mut out, c),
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

#[cfg(test)]
mod tests;

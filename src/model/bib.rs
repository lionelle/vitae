//! `publications.bib`: publications and talks as BibTeX/BibLaTeX.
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
//!
//! An entry whose `keywords` include `talk` is a talk ([`Talk`]), not a
//! publication: the file holds both, as BibLaTeX's
//! `\printbibliography[keyword=talk]` and `[notkeyword=talk]` split it.

use std::collections::HashSet;
use std::hash::BuildHasher;

use biblatex::{Bibliography, ChunksExt, ParseErrorKind, RawBibliography, RawEntry};
use schemars::JsonSchema;
use serde::Serialize;

use super::{Entry, entry_id, is_false};
use crate::date::Date;
use crate::id;
use crate::problem::{Checker, Problem};

/// The file this module maps.
pub const FILE: &str = "publications.bib";

pub mod entry;
pub mod talk;

pub use entry::{BibEntry, escape};
pub use talk::Talk;

/// The fields vitae adds to BibLaTeX's own.
pub mod field {
    /// An award (`Best Paper, SIGCSE 2025`).
    pub const AWARD: &str = "award";
    /// The venue's short name (`SIGCSE 2025`).
    pub const VENUESHORT: &str = "venueshort";
    /// The kind, when the entry type does not say it (`abstract`).
    pub const CVTYPE: &str = "cvtype";
    /// The venue as the CV shows it, when it is not the book or journal.
    pub const CVVENUE: &str = "cvvenue";
    /// `true` forces the entry into the short CV, `false` out.
    pub const CVSHORT: &str = "cvshort";
    /// Imported and not yet checked.
    pub const CVREVIEW: &str = "cvreview";
    /// The OpenAlex work id (`W…`).
    pub const OPENALEX: &str = "openalex";
    /// The DOI (a standard field, named here because vitae matches on it).
    pub const DOI: &str = "doi";
    /// The title.
    pub const TITLE: &str = "title";
    /// The authors (a talk's speakers).
    pub const AUTHOR: &str = "author";
    /// BibLaTeX's keywords; `talk` among them makes the entry a talk.
    pub const KEYWORDS: &str = "keywords";
    /// What kind of work (BibLaTeX's `type`): a talk's kind (`Panelist`).
    pub const TYPE: &str = "type";
    /// The event a talk was given at (BibLaTeX's `eventtitle`).
    pub const EVENTTITLE: &str = "eventtitle";
    /// When the event was held, as written (`July 1--3, 2026`).
    pub const EVENTDATES: &str = "eventdates";
    /// Where the event was held (BibLaTeX's `venue`).
    pub const VENUE: &str = "venue";
}

/// The fields a place is read from, in order (BibLaTeX's `venue`, then the
/// older `location` and `address`).
const PLACE_FIELDS: [&str; 3] = [field::VENUE, "location", "address"];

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
    /// Every kind.
    pub const ALL: [Self; 6] = [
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

    /// The entry type a new entry of this kind gets, and the `cvtype` it
    /// needs (for kinds the entry type alone does not say).
    #[must_use]
    pub fn entry_type(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Conference => ("inproceedings", None),
            Self::Abstract | Self::Workshop => ("inproceedings", Some(self.name())),
            Self::Journal => ("article", None),
            Self::Chapter => ("incollection", None),
            Self::Other => ("misc", None),
        }
    }

    /// The field a new entry of this kind names its venue in.
    #[must_use]
    pub fn venue_field(self) -> &'static str {
        match self {
            Self::Journal => "journal",
            Self::Other => "howpublished",
            _ => "booktitle",
        }
    }

    /// Every kind's name, for messages: `conference, abstract, …`.
    #[must_use]
    pub fn names() -> String {
        let names: Vec<&str> = Self::ALL.iter().map(|k| k.name()).collect();
        names.join(", ")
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

/// The result of reading a `.bib` file: the publications and talks that
/// read cleanly, and a problem for each entry that did not.
#[derive(Debug, Default)]
pub struct Parsed {
    /// Publications, in file order.
    pub publications: Vec<Publication>,
    /// Talks (entries whose `keywords` include `talk`), in file order.
    pub talks: Vec<Talk>,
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
    check_raw(src, &raw, &mut parsed.problems);
    for entry in &raw.entries {
        let key = entry.v.key.v;
        let Some(resolved) = bib.get(key) else {
            continue;
        };
        read_into(&mut parsed, resolved, entry.v.kind.v);
    }
    parsed
}

/// Reads one resolved entry of type `kind` into `parsed`: a talk when its
/// `keywords` say so, else a publication.
fn read_into(parsed: &mut Parsed, entry: &biblatex::Entry, kind: &str) {
    let fields = Fields {
        entry,
        key: entry.key.as_str(),
    };
    let mut check = Checker::new(FILE, &mut parsed.problems);
    let keywords = fields.text(field::KEYWORDS).unwrap_or_default();
    if talk::is_talk(&keywords) {
        parsed.talks.extend(talk::read(&fields, &mut check));
        return;
    }
    if talk::is_almost_talk(&keywords) {
        let message = "has `talk` in another case or after a `;`, which biblatex's \
                       keyword=talk does not match: write `talk` between commas to make it a talk";
        check.field_warning(fields.key, field::KEYWORDS, message);
    }
    parsed
        .publications
        .extend(read_entry(&fields, kind, &mut check));
}

/// `problems`, each as its field and message (`` `title` is missing ``),
/// in one line: for an entry vitae is writing, whose file and key the
/// message gives already.
#[must_use]
pub fn describe(problems: &[Problem]) -> String {
    let each = problems.iter().map(|p| match &p.field {
        Some(field) => format!("`{field}` {}", p.message),
        None => p.message.clone(),
    });
    each.collect::<Vec<_>>().join("; ")
}

/// Records what in the file could change what BibTeX reads, beyond what
/// vitae reads: an entry that would not write back as one entry
/// ([`entry::BibEntry::check`]) is an error; an `@preamble` (TeX that
/// BibTeX runs in every paper using the file) or `@string` is a warning.
fn check_raw(src: &str, raw: &RawBibliography<'_>, found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    // A warning, not an error: an entry left alone changes nothing BibTeX
    // reads, and refusing the file would stop every command on a `.bib`
    // that is merely unusual (a `#` join, `{\_}` in a URL).
    for spanned in &raw.entries {
        let written = entry::BibEntry::from_raw(src, &spanned.v);
        if let Err(err) = written.check() {
            let message = format!("vitae will not rewrite this entry: {err}");
            check.warning(&written.key, message);
        }
    }
    if has_preamble(src) {
        check.warning(
            "",
            "has an @preamble: TeX that BibTeX runs in any paper using this file",
        );
    }
    if !raw.abbreviations.is_empty() {
        check.warning(
            "",
            "has @string macros; vitae reads them, but writes plain values",
        );
    }
}

/// Whether `src` holds an `@preamble` as BibTeX finds one: it has no `%`
/// comments, and an `@comment` hides nothing after its first word.
fn has_preamble(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    let after_ats = lower.split('@').skip(1);
    after_ats
        .map(str::trim_start)
        .any(|rest| rest.starts_with("preamble"))
}

/// A field's value as the plain text vitae reads: TeX commands resolved,
/// braces gone, spaces collapsed.
fn plain(chunks: &[biblatex::Spanned<biblatex::Chunk>]) -> String {
    let value = chunks.format_verbatim();
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The entry `raw` of `src`, each value rewritten as the plain text vitae
/// reads from it (`plain`), to be written back escaped. BibTeX fetched
/// from a registry can hold any TeX (anyone can mint a DOI); this way none
/// of it reaches the `.bib`, where a paper built from it would run it.
///
/// # Errors
///
/// When `src` does not resolve (an `@string` it never defines, say).
pub fn plain_entry(src: &str, raw: &RawEntry<'_>) -> Result<entry::BibEntry, String> {
    let bib = Bibliography::parse(src).map_err(|err| err.kind.to_string())?;
    let parsed = bib.get(raw.key.v).ok_or("the entry does not resolve")?;
    let mut entry = entry::BibEntry::new(raw.kind.v, raw.key.v);
    for pair in &raw.fields {
        let name = pair.key.v.to_ascii_lowercase();
        if let Some(chunks) = parsed.get(&name) {
            entry.push(&name, plain(chunks));
        }
    }
    Ok(entry)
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

/// Reads one resolved entry of type `kind` as a publication, recording
/// problems in `check`. `None` when the entry lacks something every
/// publication needs.
fn read_entry(fields: &Fields<'_>, kind: &str, check: &mut Checker<'_>) -> Option<Publication> {
    let key = fields.key;
    let kind = fields.kind(kind, check);
    let date = fields.date(check);
    let title = fields.required(field::TITLE, check);
    let authors = fields.authors();
    if authors.is_empty() {
        check.error(key, field::AUTHOR, "is missing");
    }
    let (title, date) = (title?, date?);
    let authors = (!authors.is_empty()).then_some(authors)?;
    let publication = fields.publication(kind, title, authors, date, check);
    check.web_address(key, "url", publication.url.as_deref());
    Some(publication)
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
        let value = plain(self.entry.get(name)?);
        (!value.is_empty()).then_some(value)
    }

    /// The first of `names` that is present.
    fn first(&self, names: &[&str]) -> Option<String> {
        names.iter().find_map(|name| self.text(name))
    }

    /// Where the event was held.
    fn place(&self) -> Option<String> {
        self.first(&PLACE_FIELDS)
    }

    /// The field `name` as [`Fields::text`] reads it, recording an error
    /// when it is missing.
    fn required(&self, name: &str, check: &mut Checker<'_>) -> Option<String> {
        let value = self.text(name);
        if value.is_none() {
            check.error(self.key, name, "is missing");
        }
        value
    }

    /// Whether the entry is a talk: its `keywords` include `talk`.
    fn is_talk(&self) -> bool {
        self.text(field::KEYWORDS)
            .is_some_and(|keywords| talk::is_talk(&keywords))
    }

    /// The kind: `cvtype` if set, else implied by the entry type.
    fn kind(&self, entry_type: &str, check: &mut Checker<'_>) -> PubKind {
        let Some(cvtype) = self.text(field::CVTYPE) else {
            return PubKind::from_entry_type(entry_type);
        };
        PubKind::from_name(&cvtype).unwrap_or_else(|| {
            let message = format!("must be one of {}", PubKind::names());
            check.error(self.key, field::CVTYPE, message);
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
                check.error(self.key, name, "must be true or false");
                None
            }
        }
    }

    /// The page count, recording a problem when it is not a number.
    fn page_count(&self, check: &mut Checker<'_>) -> Option<u32> {
        let value = self.text("pagetotal")?;
        value
            .parse()
            .map_err(|_| check.error(self.key, "pagetotal", "must be a number"))
            .ok()
    }

    /// The venue as the CV shows it.
    fn venue(&self, kind: PubKind) -> Option<String> {
        let standard: &[&str] = match kind {
            PubKind::Journal => &["journaltitle", "journal"],
            _ => &["booktitle", "journaltitle", "journal", "howpublished"],
        };
        self.text(field::CVVENUE).or_else(|| self.first(standard))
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
            venue_short: self.text(field::VENUESHORT),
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
            location: self.place(),
            event_dates: self.text(field::EVENTDATES),
            doi: self.text(field::DOI).map(|doi| bare_doi(&doi)),
            url: self.text("url"),
            award: self.text(field::AWARD),
            short: self.flag(field::CVSHORT, check),
            review: self.flag(field::CVREVIEW, check).unwrap_or(false),
            openalex: self.text(field::OPENALEX),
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

/// The base of every DOI link.
pub const DOI_URL: &str = "https://doi.org/";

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

/// The publication in `publications` with DOI `doi`, compared without
/// prefixes and case.
#[must_use]
pub fn with_doi<'a>(publications: &'a [Publication], doi: &str) -> Option<&'a Publication> {
    let key = doi_key(doi);
    publications
        .iter()
        .find(|p| p.doi.as_deref().is_some_and(|d| doi_key(d) == key))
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

/// The citation keys of `publications` and `talks`, in lowercase: they
/// share one file, and BibTeX ignores case, so a new key must differ from
/// these in more than case.
#[must_use]
pub fn keys(publications: &[Publication], talks: &[Talk]) -> HashSet<String> {
    entries(publications, talks)
        .map(|(key, _)| key.to_ascii_lowercase())
        .collect()
}

/// Every entry's key, and whether it is still to review: the publications,
/// then the talks.
fn entries<'a>(
    publications: &'a [Publication],
    talks: &'a [Talk],
) -> impl Iterator<Item = (&'a str, bool)> {
    let papers = publications.iter().map(|p| (p.key.as_str(), p.review));
    papers.chain(talks.iter().map(|t| (t.key.as_str(), t.review)))
}

/// Records repeated citation keys (errors), repeated DOIs and entries
/// still to review (warnings) in `found`, across publications and talks.
/// (Other problems are found while parsing.)
pub fn check(publications: &[Publication], talks: &[Talk], found: &mut Vec<Problem>) {
    let mut check = Checker::new(FILE, found);
    let keys: Vec<&str> = entries(publications, talks).map(|(key, _)| key).collect();
    check_keys(&keys, &mut check);
    check_dois(publications, &mut check);
    for (key, _) in entries(publications, talks).filter(|(_, review)| *review) {
        check.warning(key, "imported and not yet reviewed (remove `cvreview`)");
    }
}

/// Records an error for each of `keys` that another repeats.
fn check_keys(keys: &[&str], check: &mut Checker<'_>) {
    // BibTeX ignores a key's case: `Ab2020` repeats `ab2020`, and it then
    // skips the rest of that entry, reading what follows as BibTeX.
    let lower: Vec<String> = keys.iter().map(|key| key.to_ascii_lowercase()).collect();
    for (key, lowered) in keys.iter().zip(&lower) {
        if lower.iter().filter(|other| *other == lowered).count() > 1 {
            let message = "is used by more than one entry (BibTeX ignores case)";
            check.error(key, "key", message);
        }
    }
}

/// Records a warning for each publication whose DOI an earlier one has.
fn check_dois(publications: &[Publication], check: &mut Checker<'_>) {
    let mut seen: Vec<(String, &str)> = Vec::new();
    for publication in publications {
        let Some(doi) = publication.doi.as_deref().map(doi_key) else {
            continue;
        };
        match seen.iter().find(|(d, _)| *d == doi) {
            Some((_, first)) => {
                check.warning(&publication.key, format!("has the DOI of `{first}`"));
            }
            None => seen.push((doi, &publication.key)),
        }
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

#[cfg(test)]
mod tests;

//! `vitae pubs import` and `vitae pubs sync`: an author's works from
//! OpenAlex into the `.bib`. A work already there (same OpenAlex id, same
//! DOI, or same title within a year) is skipped. A new one is written from
//! doi.org's BibTeX when it has a DOI (Crossref's metadata when doi.org has
//! none), else from OpenAlex's own record, and is marked `cvreview` until
//! the user has looked at it.

use std::collections::HashSet;

use serde_json::Value;

use crate::date::Date;
use crate::edit::fields::Fields;
use crate::edit::{self, Changed, papers};
use crate::error::{Error, Result};
use crate::fetch::openalex::{self, Query, title_key};
use crate::fetch::{self, Http, Work};
use crate::model::bib::entry::NEW_KEY;
use crate::model::bib::{self, Publication, Talk, field};
use crate::prompt::Ask;
use crate::store::Store;

/// A work OpenAlex lists, and the entry that already holds it, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The work.
    pub work: Work,
    /// The key of the `.bib` entry that already holds it.
    pub existing: Option<String>,
}

/// The works OpenAlex lists for `author` (or, without one, the `openalex`
/// id in `profile.yml`) published in `since` or later, newest first, each
/// matched against the `.bib`: its papers, and its talks by OpenAlex id.
///
/// # Errors
///
/// [`Error::Usage`] when there is no author id, [`Error::External`] when
/// OpenAlex fails, and any error reading the folder.
pub fn candidates(
    store: &Store,
    http: &dyn Http,
    author: Option<&str>,
    since: Option<i32>,
) -> Result<Vec<Candidate>> {
    let loaded = store.load()?;
    let author = author
        .or(loaded.cv.profile.openalex.as_deref())
        .ok_or_else(|| {
            Error::Usage("no OpenAlex author id: set `openalex` in profile.yml, or give one".into())
        })?;
    let settings = &loaded.settings.openalex;
    let query = Query {
        author,
        since,
        email: settings.email.as_deref(),
        api_key: settings.api_key.as_deref(),
    };
    let works = openalex::works(http, &query)?;
    let cv = &loaded.cv;
    let candidates = works.into_iter().map(|work| Candidate {
        existing: existing(&cv.publications, &work).or_else(|| talk_of(&cv.talks, &work)),
        work,
    });
    Ok(candidates.collect())
}

/// The key of the talk that is `work` by its OpenAlex id: a work imported
/// as a paper and then made a talk. Titles are not matched, since a talk
/// often shares a paper's title.
fn talk_of(talks: &[Talk], work: &Work) -> Option<String> {
    let id = work.openalex.as_deref()?;
    let talk = talks.iter().find(|t| t.openalex.as_deref() == Some(id));
    talk.map(|t| t.key.clone())
}

/// The new works among `candidates`.
#[must_use]
pub fn new_works(candidates: Vec<Candidate>) -> Vec<Work> {
    let new = candidates.into_iter().filter(|c| c.existing.is_none());
    new.map(|c| c.work).collect()
}

/// The key of the publication that is `work`: the same OpenAlex id, the
/// same DOI, or the same title (case, accents, punctuation and braces
/// ignored) within a year, which also catches a preprint imported before
/// its published version.
fn existing(publications: &[Publication], work: &Work) -> Option<String> {
    let id = work.openalex.as_deref();
    let by_id = publications
        .iter()
        .find(|p| id.is_some() && p.openalex.as_deref() == id);
    let by_doi = || {
        work.doi
            .as_deref()
            .and_then(|doi| bib::with_doi(publications, doi))
    };
    let (title, year) = (title_key(&work.title), work.date.map(Date::year));
    let by_title = || {
        let near = |p: &Publication| year.is_some_and(|y| p.date.year().abs_diff(y) <= 1);
        let same = |p: &&Publication| title_key(&p.title) == title && near(p);
        publications.iter().find(same)
    };
    by_id
        .or_else(by_doi)
        .or_else(by_title)
        .map(|p| p.key.clone())
}

/// A one-line label for a work, for lists and prompts.
#[must_use]
pub fn label(work: &Work) -> String {
    let year = work.date.map_or_default(|d| format!(" ({})", d.year()));
    let venue = work.venue.as_deref().map_or_default(|v| format!(", {v}"));
    format!("{}{venue}{year}", work.title)
}

/// Asks which of `works` to import (all picked to begin with).
///
/// # Errors
///
/// When the question cannot be asked.
pub fn select(ask: &mut dyn Ask, works: Vec<Work>) -> Result<Vec<Work>> {
    if works.is_empty() {
        return Ok(works);
    }
    let labels: Vec<String> = works.iter().map(label).collect();
    let picked: HashSet<usize> = ask
        .choose_many("Import which works", &labels)?
        .into_iter()
        .collect();
    let kept = works
        .into_iter()
        .enumerate()
        .filter(|(i, _)| picked.contains(i));
    Ok(kept.map(|(_, work)| work).collect())
}

/// The BibTeX for each of `works`, with the fields to set on it: the
/// OpenAlex id, and `cvreview`. doi.org's BibTeX (or Crossref's metadata)
/// when the work has a DOI, they answer, and the answer reads as a
/// publication; OpenAlex's record otherwise.
#[must_use]
pub fn bibtex(http: &dyn Http, works: &[Work]) -> Vec<(String, Fields)> {
    let entry = |work: &Work| {
        let fetched = work
            .doi
            .as_deref()
            .and_then(|doi| fetch::doi_bibtex(http, doi).ok());
        let fetched = fetched.filter(|text| reads_as_publication(text));
        let bibtex = fetched.unwrap_or_else(|| work.to_entry(NEW_KEY).to_bibtex());
        let mut fields = Fields::new();
        fields.insert(field::CVREVIEW.into(), Value::from("true"));
        if let Some(id) = &work.openalex {
            fields.insert(field::OPENALEX.into(), Value::from(id.as_str()));
        }
        (bibtex, fields)
    };
    works.iter().map(entry).collect()
}

/// Whether `bibtex` holds an entry vitae can add: it parses, and has a
/// title, authors and a date.
fn reads_as_publication(bibtex: &str) -> bool {
    papers::add_bibtex("", bibtex, &Fields::new(), &HashSet::<String>::new()).is_ok()
}

/// Imports `works` into the `.bib` in one change.
///
/// # Errors
///
/// As [`edit::add_bibtex`].
pub fn import(store: &Store, http: &dyn Http, works: &[Work]) -> Result<Changed> {
    edit::add_bibtex(store, bibtex(http, works))
}

/// The entries [`import`] would append for `works`, as BibTeX, without
/// writing anything.
///
/// # Errors
///
/// When the folder cannot be read or an entry does not read back as a
/// publication.
pub fn preview(store: &Store, http: &dyn Http, works: &[Work]) -> Result<String> {
    let cv = store.load()?.cv;
    let taken = bib::keys(&cv.publications, &cv.talks);
    Ok(papers::add_all("", &bibtex(http, works), &taken)?.0)
}

/// What `vitae pubs import` is asked to do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options<'a> {
    /// The OpenAlex author id; `None` takes the one in `profile.yml`.
    pub author: Option<&'a str>,
    /// Only works published in this year or later.
    pub since: Option<i32>,
    /// Ask which of the new works to import.
    pub select: bool,
    /// Show the BibTeX that would be added, and write nothing.
    pub dry_run: bool,
    /// Import only these new works, by OpenAlex id (`W…`, or its URL).
    pub only: Option<&'a [String]>,
}

/// What an import found and did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every work OpenAlex lists (this many) is in the `.bib` already.
    NothingNew(usize),
    /// There were this many new works, and none was picked.
    NonePicked(usize),
    /// What a dry run would add: the works, and their BibTeX.
    Preview(Vec<Work>, String),
    /// The works added, and what changed.
    Imported(Changed, Vec<Work>),
}

/// Imports an author's new works: lists them, lets `ask` pick among them
/// when `options.select`, then previews or adds them.
///
/// # Errors
///
/// [`Error::Usage`] when `select` is asked for with no one to ask, and as
/// [`candidates`] and [`import`].
pub fn run(
    store: &Store,
    http: &dyn Http,
    ask: Option<&mut dyn Ask>,
    options: &Options<'_>,
) -> Result<Outcome> {
    let ask = match ask {
        None if options.select => {
            return Err(Error::Usage("--select needs a terminal to ask at".into()));
        }
        ask => ask.filter(|_| options.select),
    };
    let candidates = candidates(store, http, options.author, options.since)?;
    let found = candidates.len();
    let works = new_works(candidates);
    if works.is_empty() {
        return Ok(Outcome::NothingNew(found));
    }
    let new = works.len();
    let works = pick(works, options.only, ask)?;
    if works.is_empty() {
        return Ok(Outcome::NonePicked(new));
    }
    if options.dry_run {
        let bibtex = preview(store, http, &works)?;
        return Ok(Outcome::Preview(works, bibtex));
    }
    Ok(Outcome::Imported(import(store, http, &works)?, works))
}

/// The new `works` to import: those `only` names (every one must be among
/// them), then those `ask` picks.
fn pick(works: Vec<Work>, only: Option<&[String]>, ask: Option<&mut dyn Ask>) -> Result<Vec<Work>> {
    let works = match only {
        Some(ids) => only_these(works, ids)?,
        None => works,
    };
    match ask {
        Some(ask) => select(ask, works),
        None => Ok(works),
    }
}

/// The works among `works` with the OpenAlex ids `ids`.
///
/// # Errors
///
/// [`Error::Usage`] naming any id that is not among them (a typo, or a
/// work already in the `.bib`).
fn only_these(works: Vec<Work>, ids: &[String]) -> Result<Vec<Work>> {
    let ids: Vec<String> = ids.iter().map(|id| openalex::work_id(id)).collect();
    let has = |id: &String| works.iter().any(|w| w.openalex.as_ref() == Some(id));
    let missing: Vec<&str> = ids
        .iter()
        .filter(|id| !has(id))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        let message = format!("not among the new works: {}", missing.join(", "));
        return Err(Error::Usage(message));
    }
    let wanted = |w: &Work| w.openalex.as_ref().is_some_and(|id| ids.contains(id));
    Ok(works.into_iter().filter(wanted).collect())
}

#[cfg(test)]
mod tests;

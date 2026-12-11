//! `vitae pubs import` and `vitae pubs sync`: an author's works from
//! OpenAlex into the `.bib`. A work already there (same OpenAlex id, same
//! DOI, or same title and year) is skipped; a new one is written from
//! doi.org's BibTeX when it has a DOI, else from OpenAlex's record, and is
//! marked `cvreview` until the user has looked at it.

use std::collections::HashSet;

use serde_json::Value;

use crate::date::Date;
use crate::edit::fields::Fields;
use crate::edit::{self, Changed, papers};
use crate::error::{Error, Result};
use crate::fetch::openalex::{self, Query, title_key};
use crate::fetch::{self, Http, Work};
use crate::model::bib::{self, Publication};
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
/// matched against the `.bib`.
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
            Error::Usage(
                "no OpenAlex author id: set `openalex` in profile.yml or pass --openalex".into(),
            )
        })?;
    let settings = &loaded.settings.openalex;
    let query = Query {
        author,
        since,
        email: settings.email.as_deref(),
        api_key: settings.api_key.as_deref(),
    };
    let works = openalex::works(http, &query)?;
    let publications = &loaded.cv.publications;
    let candidates = works.into_iter().map(|work| Candidate {
        existing: existing(publications, &work),
        work,
    });
    Ok(candidates.collect())
}

/// The new works among `candidates`.
#[must_use]
pub fn new_works(candidates: Vec<Candidate>) -> Vec<Work> {
    let new = candidates.into_iter().filter(|c| c.existing.is_none());
    new.map(|c| c.work).collect()
}

/// The key of the publication that is `work`: the same OpenAlex id, the
/// same DOI, or the same title (case, accents, punctuation and braces
/// ignored) and year.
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
        let same = |p: &&Publication| title_key(&p.title) == title && Some(p.date.year()) == year;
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
/// when the work has a DOI and they answer; OpenAlex's record otherwise.
#[must_use]
pub fn bibtex(http: &dyn Http, works: &[Work]) -> Vec<(String, Fields)> {
    let entry = |work: &Work| {
        let fetched = work
            .doi
            .as_deref()
            .and_then(|doi| fetch::doi_bibtex(http, doi).ok());
        let bibtex = fetched.unwrap_or_else(|| work.to_entry("new").to_bibtex());
        let mut fields = Fields::new();
        fields.insert("cvreview".into(), Value::from("true"));
        if let Some(id) = &work.openalex {
            fields.insert("openalex".into(), Value::from(id.as_str()));
        }
        (bibtex, fields)
    };
    works.iter().map(entry).collect()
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
    let taken: HashSet<String> = cv.publications.iter().map(|p| p.key.clone()).collect();
    Ok(papers::add_all("", &bibtex(http, works), &taken)?.0)
}

#[cfg(test)]
mod tests;

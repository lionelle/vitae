//! Citation and talk formatting, shared by the CVs and the export.
//!
//! Formatting is done here rather than by biber so the CV keeps its own
//! rules: your name in bold, awards first, the short CV's venue-only form.

use crate::model::bib::{PubKind, Publication};
use crate::model::presentations::Talk;
use crate::rich::Rich;

/// How much of a citation to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    /// Every detail, with the DOI.
    Full,
    /// Authors, year, title and the venue's short name.
    Brief,
}

/// The base of every DOI link.
const DOI_URL: &str = "https://doi.org/";

/// `publication` as a citation, with any of `self_names` in bold.
#[must_use]
pub fn citation(publication: &Publication, self_names: &[String], length: Length) -> Rich {
    let mut rich = Rich::default();
    if let Some(award) = &publication.award {
        rich.award(award).plain(". ");
    }
    rich.append(&authors(&publication.authors, self_names));
    rich.plain(&format!(". {}. ", publication.date.year()));
    rich.plain(&sentence(&publication.title)).plain(" ");
    if length == Length::Brief {
        let venue = publication
            .venue_short
            .as_ref()
            .or(publication.venue.as_ref());
        if let Some(venue) = venue {
            rich.emph(venue).plain(".");
        }
        return trimmed(rich);
    }
    rich.append(&venue_details(publication));
    if let Some(doi) = &publication.doi {
        let url = format!("{DOI_URL}{doi}");
        rich.link(&url, &url);
    }
    trimmed(rich)
}

/// The venue part of a full citation, by kind.
fn venue_details(publication: &Publication) -> Rich {
    let mut rich = Rich::default();
    match publication.kind {
        PubKind::Chapter => chapter_venue(publication, &mut rich),
        PubKind::Journal => journal_venue(publication, &mut rich),
        _ => proceedings_venue(publication, &mut rich),
    }
    rich
}

/// "In *Book*, Editors (Eds.). Publisher, Chapter 9, 92–107. "
fn chapter_venue(publication: &Publication, rich: &mut Rich) {
    let book = publication.book.as_ref().or(publication.venue.as_ref());
    if let Some(book) = book {
        rich.plain("In ").emph(book);
    }
    if let Some(editors) = &publication.editors {
        rich.plain(&format!(", {editors} (Eds.)"));
    }
    rich.plain(". ");
    let chapter = publication.chapter.as_ref().map(|c| format!("Chapter {c}"));
    let tail = [
        publication.publisher.clone(),
        chapter,
        publication.pages.clone(),
    ];
    push_tail(rich, &tail);
}

/// "*Journal*, 12(3), 1–20. "
fn journal_venue(publication: &Publication, rich: &mut Rich) {
    if let Some(venue) = &publication.venue {
        rich.emph(venue);
    }
    for part in [&publication.volume, &publication.number, &publication.pages]
        .into_iter()
        .flatten()
    {
        rich.plain(&format!(", {part}"));
    }
    rich.plain(". ");
}

/// "In *Proceedings* (SHORT), dates, place. Publisher, pages. "
fn proceedings_venue(publication: &Publication, rich: &mut Rich) {
    if let Some(venue) = &publication.venue {
        rich.plain("In ").emph(venue);
        if let Some(short) = &publication.venue_short {
            rich.plain(&format!(" ({short})"));
        }
        for part in [&publication.event_dates, &publication.location]
            .into_iter()
            .flatten()
        {
            rich.plain(&format!(", {part}"));
        }
        rich.plain(". ");
    }
    let pages = publication
        .pages
        .clone()
        .or_else(|| publication.page_count.map(|n| format!("{n} pages")));
    push_tail(rich, &[publication.publisher.clone(), pages]);
}

/// Appends the parts that are present, joined by commas, with a full stop.
fn push_tail(rich: &mut Rich, parts: &[Option<String>]) {
    let parts: Vec<&str> = parts.iter().flatten().map(String::as_str).collect();
    if !parts.is_empty() {
        rich.plain(&format!("{}. ", parts.join(", ")));
    }
}

/// "A, B, and C", with any of `self_names` in bold.
#[must_use]
pub fn authors(names: &[String], self_names: &[String]) -> Rich {
    let mut rich = Rich::default();
    let count = names.len();
    for (i, name) in names.iter().enumerate() {
        rich.plain(separator(i, count));
        if self_names.iter().any(|own| own == name) {
            rich.strong(name);
        } else {
            rich.plain(name);
        }
    }
    rich
}

/// What goes before name `index` of `count` in an author list.
fn separator(index: usize, count: usize) -> &'static str {
    match (index, count) {
        (0, _) => "",
        (1, 2) => " and ",
        (i, n) if i + 1 == n => ", and ",
        _ => ", ",
    }
}

/// `title` ending in a full stop, unless it already ends in punctuation.
fn sentence(title: &str) -> String {
    if title.ends_with(['?', '!', '.']) {
        title.to_owned()
    } else {
        format!("{title}.")
    }
}

/// `rich` without trailing spaces.
fn trimmed(mut rich: Rich) -> Rich {
    if let Some(last) = rich.0.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    rich
}

/// A talk: "**Kind:** speakers, “Title”, event. When"
#[must_use]
pub fn talk(talk: &Talk) -> Rich {
    let mut rich = Rich::default();
    rich.strong(&format!("{}:", talk.kind)).plain(" ");
    if let Some(speakers) = &talk.speakers {
        rich.plain(&format!("{speakers}, "));
    }
    let title = if talk.quoted {
        format!("“{}”", talk.title)
    } else {
        talk.title.clone()
    };
    let when = talk.when.clone().unwrap_or_else(|| talk.date.pretty());
    rich.plain(&format!("{title}, {}. {when}", talk.event));
    rich
}

#[cfg(test)]
mod tests;

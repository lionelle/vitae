//! Citation and talk formatting, shared by the CVs and the export.
//!
//! Formatting is done here rather than by biber so the CV keeps its own
//! rules: the names `self_names` lists in bold, awards first, the short
//! CV's venue-only form.

use crate::model::bib::{DOI_URL, PubKind, Publication, Talk};
use crate::rich::Rich;

/// How much of a citation to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    /// Every detail, with the DOI.
    Full,
    /// Authors, year, title and the venue's short name.
    Brief,
}

/// `publication` as a citation, with any of `self_names` in bold. Missing
/// parts are left out without leaving stray punctuation; the link is the
/// DOI, else the URL.
#[must_use]
pub fn citation(publication: &Publication, self_names: &[String], length: Length) -> Rich {
    let mut rich = head(publication, self_names);
    if length == Length::Brief {
        if let Some(venue) = publication
            .venue_short
            .as_ref()
            .or(publication.venue.as_ref())
        {
            rich.emph(venue);
            stop(&mut rich);
        }
        return trimmed(rich);
    }
    rich.append(&venue_details(publication));
    if let Some(url) = link(publication.doi.as_deref(), publication.url.as_deref()) {
        rich.link(&url, &url);
    }
    trimmed(rich)
}

/// Where a publication links: its DOI resolved, else its `url`.
#[must_use]
pub fn link(doi: Option<&str>, url: Option<&str>) -> Option<String> {
    doi.map(|doi| format!("{DOI_URL}{doi}"))
        .or_else(|| url.map(str::to_owned))
}

/// Award, authors, year and title, each ended.
fn head(publication: &Publication, self_names: &[String]) -> Rich {
    let mut rich = Rich::default();
    if let Some(award) = &publication.award {
        rich.award(award);
        stop(&mut rich);
    }
    if !publication.authors.is_empty() {
        rich.append(&authors(&publication.authors, self_names));
        stop(&mut rich);
    }
    rich.plain(&publication.date.year().to_string());
    stop(&mut rich);
    rich.plain(&publication.title);
    stop(&mut rich);
    rich
}

/// Ends a part of a citation: a full stop and a space, or just a space when
/// the text already ends in `.`, `?` or `!`.
fn stop(rich: &mut Rich) {
    let last = rich
        .0
        .last()
        .and_then(|span| span.text.trim_end().chars().last());
    if matches!(last, Some('.' | '?' | '!')) {
        rich.plain(" ");
    } else {
        rich.plain(". ");
    }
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
        let comma = if book.is_some() { ", " } else { "" };
        rich.plain(&format!("{comma}{editors} (Eds.)"));
    }
    if book.is_some() || publication.editors.is_some() {
        stop(rich);
    }
    let chapter = publication.chapter.as_ref().map(|c| format!("Chapter {c}"));
    push_tail(
        rich,
        &[
            publication.publisher.clone(),
            chapter,
            publication.pages.clone(),
        ],
    );
}

/// "*Journal*, 12(3), 1–20. "
fn journal_venue(publication: &Publication, rich: &mut Rich) {
    let issue = match (&publication.volume, &publication.number) {
        (Some(volume), Some(number)) => Some(format!("{volume}({number})")),
        (volume, number) => volume.clone().or_else(|| number.clone()),
    };
    let rest: Vec<String> = [issue, publication.pages.clone()]
        .into_iter()
        .flatten()
        .collect();
    if let Some(venue) = &publication.venue {
        rich.emph(venue);
        if !rest.is_empty() {
            rich.plain(", ");
        }
    }
    rich.plain(&rest.join(", "));
    if publication.venue.is_some() || !rest.is_empty() {
        stop(rich);
    }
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
        stop(rich);
    }
    let pages = publication
        .pages
        .clone()
        .or_else(|| publication.page_count.map(|n| format!("{n} pages")));
    push_tail(rich, &[publication.publisher.clone(), pages]);
}

/// Appends the parts that are present, joined by commas, ending the part.
fn push_tail(rich: &mut Rich, parts: &[Option<String>]) {
    let parts: Vec<&str> = parts.iter().flatten().map(String::as_str).collect();
    if !parts.is_empty() {
        rich.plain(&parts.join(", "));
        stop(rich);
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

/// `rich` without trailing spaces.
fn trimmed(mut rich: Rich) -> Rich {
    if let Some(last) = rich.0.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    rich
}

/// A talk: "**Kind:** speakers, “Title”, event, place. When", with any
/// of `self_names` among the speakers in bold, as in an author list. When
/// is the event's dates as written, else the talk's date.
#[must_use]
pub fn talk(talk: &Talk, self_names: &[String]) -> Rich {
    let mut rich = Rich::default();
    rich.strong(&format!("{}:", talk.kind)).plain(" ");
    if !talk.speakers.is_empty() {
        rich.append(&authors(&talk.speakers, self_names));
        rich.plain(", ");
    }
    let place = talk.location.as_ref().map_or_default(|p| format!(", {p}"));
    let when = talk
        .event_dates
        .clone()
        .unwrap_or_else(|| talk.date.pretty());
    rich.plain(&format!("“{}”, {}{place}. {when}", talk.title, talk.event));
    rich
}

#[cfg(test)]
mod tests;

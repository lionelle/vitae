//! `vitae export`: a public JSON snapshot of the CV for a website. It holds
//! everything but `private.yml` (which it never reads) and what is marked
//! to stay off the website: `site: false` courses, roles, projects and
//! user-defined sections, publications and talks still to review, and
//! service roles' notes (unless `[site] service_notes` publishes them).
//! Citations and talks come preformatted, both as styled spans and as plain
//! text, so the website formats them the way the CVs do.

use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;

use crate::cite::{self, Length};
use crate::config::Settings;
use crate::error::Result;
use crate::fsutil::write_atomic;
use crate::model::teaching::Course;
use crate::model::{
    Advising, CustomSection, Cv, Grants, Position, Profile, Project, Publication, ServiceGroup,
    Story, Talk,
};
use crate::rich::Rich;
use crate::store::Store;

/// The version of the export's shape. Raised on any change a reader could
/// trip over (a field removed, renamed or retyped), and noted in the
/// changelog.
pub const SCHEMA_VERSION: u32 = 2;

/// What writes an export: `vitae` and its version.
pub const GENERATOR: &str = concat!("vitae ", env!("CARGO_PKG_VERSION"));

/// Whether `text` is an export vitae wrote, whatever its version: the only
/// file `export` may replace.
#[must_use]
pub fn is_export(text: &str) -> bool {
    text.contains(r#""generator": "vitae "#)
}

/// The JSON `vitae export` writes.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Export {
    /// The version of this shape (1), raised on any change a reader could
    /// trip over.
    pub schema_version: u32,
    /// What wrote it (`vitae 0.1.0`).
    pub generator: String,
    /// Who it is about.
    pub profile: Profile,
    /// Positions, as `employment.yml` lists them.
    pub employment: Vec<Position>,
    /// Courses, without those marked `site: false`.
    pub teaching: Vec<Course>,
    /// Publications, newest first, without those still to review.
    pub publications: Vec<Cited<Publication>>,
    /// Talks, newest first, without those still to review, and the note
    /// after them (`[cv] talks_note`).
    pub presentations: Talks,
    /// Service, without roles marked `site: false`, and without their notes
    /// unless `[site] service_notes`.
    pub service: Vec<ServiceGroup>,
    /// Advising.
    pub advising: Advising,
    /// Grants and awards.
    pub grants: Grants,
    /// Projects, without those marked `site: false` (the CVs may leave
    /// them all out; the export never does).
    pub projects: Vec<Project>,
    /// News stories, as `news.yml` lists them (the CVs may leave them out;
    /// the export never does).
    pub news: Vec<Story>,
    /// User-defined sections, without those marked `site: false`.
    pub sections: Vec<Named>,
}

/// An entry with its citation ready to show.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Cited<T> {
    /// The entry's fields.
    #[serde(flatten)]
    pub entry: T,
    /// How the CV shows it, as styled spans.
    pub citation: Rich,
    /// The same, as plain text.
    pub citation_text: String,
}

impl<T> Cited<T> {
    /// `entry`, shown as `citation`.
    fn new(entry: T, citation: Rich) -> Self {
        let citation_text = citation.to_plain();
        Self {
            entry,
            citation,
            citation_text,
        }
    }
}

/// The talks and the note the CV prints after them.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Talks {
    /// The closing note (`[cv] talks_note`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The talks, newest first.
    pub talks: Vec<Cited<Talk>>,
}

/// A user-defined section with its name (in the data folder, the name is
/// the file's).
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Named {
    /// The section's name (`programming-skills`).
    pub name: String,
    /// The section.
    #[serde(flatten)]
    pub section: CustomSection,
}

/// `cv` as a website may show it: without what is marked `site: false`
/// (courses, service roles, projects, user-defined sections), publications
/// and talks still to review, and service roles' notes (unless `settings`
/// publishes them: `[site] service_notes`). The export and every page of a
/// site, PDFs included, are made from it.
#[must_use]
pub fn public(cv: &Cv, settings: &Settings) -> Cv {
    let mut public = cv.clone();
    public.teaching.retain(Course::on_site);
    public.service = service(&cv.service, settings.site.service_notes);
    public.projects.retain(Project::on_site);
    public.custom.retain(|section| section.site);
    public
        .publications
        .retain(|publication| !publication.review);
    public.talks.retain(|talk| !talk.review);
    public
}

/// The public snapshot of `cv` ([`public`]), citations formatted with
/// `settings`.
#[must_use]
pub fn export(cv: &Cv, settings: &Settings) -> Export {
    let cv = &public(cv, settings);
    // Every field, so a new section left out of the export does not compile.
    let Cv {
        profile,
        employment,
        teaching,
        publications: _,
        talks: _,
        service,
        advising,
        grants,
        projects,
        news,
        custom: _,
    } = cv;
    Export {
        schema_version: SCHEMA_VERSION,
        generator: GENERATOR.to_owned(),
        profile: profile.clone(),
        employment: employment.clone(),
        teaching: teaching.clone(),
        publications: self::publications(cv, settings),
        presentations: talks(cv, settings),
        service: service.clone(),
        advising: advising.clone(),
        grants: grants.clone(),
        projects: projects.clone(),
        news: news.clone(),
        sections: sections(cv),
    }
}

/// The talks not still to review, newest first, each with its citation,
/// and the note after them (`[cv] talks_note`).
fn talks(cv: &Cv, settings: &Settings) -> Talks {
    let self_names = &settings.cv.self_names;
    let talks = cv.reviewed_talks().into_iter();
    Talks {
        note: settings.cv.talks_note.clone(),
        talks: talks
            .map(|t| Cited::new(t.clone(), cite::talk(t, self_names)))
            .collect(),
    }
}

/// The user-defined sections on the website, with their names.
fn sections(cv: &Cv) -> Vec<Named> {
    let named = cv.custom.iter().map(|s| Named {
        name: s.name.clone(),
        section: s.clone(),
    });
    named.collect()
}

/// Publications not still to review, newest first, with full citations.
fn publications(cv: &Cv, settings: &Settings) -> Vec<Cited<Publication>> {
    let self_names = &settings.cv.self_names;
    cv.reviewed_publications()
        .into_iter()
        .map(|p| Cited::new(p.clone(), cite::citation(p, self_names, Length::Full)))
        .collect()
}

/// Service groups with the roles the website shows, with their notes only
/// when `notes`; a group left with no roles is dropped.
fn service(groups: &[ServiceGroup], notes: bool) -> Vec<ServiceGroup> {
    let group = |g: &ServiceGroup| ServiceGroup {
        group: g.group.clone(),
        roles: g
            .roles
            .iter()
            .filter(|role| role.on_site())
            .map(|role| crate::model::service::Role {
                notes: if notes {
                    role.notes.clone()
                } else {
                    Vec::new()
                },
                ..role.clone()
            })
            .collect(),
    };
    groups
        .iter()
        .map(group)
        .filter(|g| !g.roles.is_empty())
        .collect()
}

/// The data folder's export, as JSON.
///
/// # Errors
///
/// When the folder has errors or cannot be read.
pub fn snapshot(store: &Store) -> Result<String> {
    let loaded = store.load()?;
    to_json(&export(&loaded.cv, &loaded.settings))
}

/// Writes the data folder's export to `path`, atomically. Returns whether
/// the file changed.
///
/// # Errors
///
/// As [`snapshot`], and when the file cannot be written.
pub fn write_to(store: &Store, path: &Path) -> Result<bool> {
    write_atomic(path, &snapshot(store)?, false)
}

/// The export as pretty JSON, ending in a newline.
///
/// # Errors
///
/// [`Error::Internal`](crate::error::Error::Internal) if it cannot be
/// serialised (which a valid CV always can).
pub fn to_json(export: &Export) -> Result<String> {
    crate::fsutil::json_text(export, "the export as JSON")
}

#[cfg(test)]
mod tests;

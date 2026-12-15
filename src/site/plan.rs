//! Which pages a site has, and its menu: the user's pages in
//! `site/pages/`, the built-in ones they leave (and `[site] hide` does not
//! drop), the not-found page, and each page's place in the menu.

use serde::Serialize;

use super::pages::{self, Kind, Page};
use super::settings::SiteSettings;
use super::theme::{self, BuiltInPage};
use crate::error::Result;
use crate::export::Export;
use crate::store::Store;

/// A page to build: one of the user's, or a built-in one.
pub(super) struct Planned {
    /// The built-in page it is, or takes the place of, by name.
    pub(super) name: Option<&'static str>,
    /// Where it is served.
    pub(super) url: String,
    /// Its title.
    pub(super) title: Option<String>,
    /// A sentence about it.
    pub(super) description: Option<String>,
    /// The layout it goes in.
    pub(super) layout: String,
    /// Its place in the default menu, if any, and its label there.
    pub(super) nav: Option<(u32, String)>,
    /// Its body.
    pub(super) body: Body,
}

/// A page's body.
pub(super) enum Body {
    /// A built-in template.
    Theme(&'static str),
    /// A file of the user's: its path (for messages), language and text.
    Own(String, Kind, String),
    /// Nothing but its layout.
    Empty,
}

/// A menu entry (`nav`), marked when it is the page being built or holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct NavItem {
    /// What it says.
    label: String,
    /// Where it goes.
    url: String,
    /// Whether it is the current page, or a section holding it.
    current: bool,
}

/// The pages to build: the user's, then the built-in ones whose data is
/// not empty and that no page of the user's takes the place of (`[site]
/// hide` leaves some out), then the not-found page.
pub(super) fn plan(store: &Store, site: &SiteSettings, data: &Export) -> Result<Vec<Planned>> {
    let own = pages::read(&store.path(&super::site_path(pages::DIR)))?;
    let mut planned: Vec<Planned> = Vec::new();
    for (i, built_in) in theme::PAGES.iter().enumerate() {
        let position = u32::try_from(i).unwrap_or(u32::MAX).saturating_add(1);
        let taken = own.iter().find(|page| page.url == built_in.url);
        match taken {
            Some(page) => planned.push(own_page(page, Some(built_in), position)),
            None if site.shows(built_in.name) && built_in.has_content(data) => {
                planned.push(theme_page(built_in, Some(position)));
            }
            None => {}
        }
    }
    let built_in_urls: Vec<&str> = theme::PAGES.iter().map(|page| page.url).collect();
    for page in own
        .iter()
        .filter(|page| !built_in_urls.contains(&page.url.as_str()))
    {
        planned.push(own_page(page, None, 0));
    }
    if !planned.iter().any(|page| page.url == theme::NOT_FOUND.url) {
        planned.push(theme_page(&theme::NOT_FOUND, None));
    }
    unlist(&mut planned, site);
    Ok(planned)
}

/// Takes the pages `[site] nav_hide` names (or a page of the user's in
/// their place) out of the default menu; they are built as usual.
fn unlist(planned: &mut [Planned], site: &SiteSettings) {
    for page in planned {
        if page.name.is_some_and(|name| site.unlisted(name)) {
            page.nav = None;
        }
    }
}

/// A built-in page, in the menu at `position` when it has one.
fn theme_page(page: &BuiltInPage, position: Option<u32>) -> Planned {
    Planned {
        name: Some(page.name),
        url: page.url.to_owned(),
        title: Some(page.title.to_owned()),
        description: None,
        layout: page.layout.to_owned(),
        nav: position.map(|at| (at, page.title.to_owned())),
        body: page.body.map_or(Body::Empty, Body::Theme),
    }
}

/// A page of the user's. One in place of a built-in page keeps that page's
/// layout (an `index.md` is the home page's introduction) and its place in
/// the menu, unless its front matter says otherwise.
fn own_page(page: &Page, replaces: Option<&BuiltInPage>, position: u32) -> Planned {
    let meta = &page.meta;
    let title = meta
        .title
        .clone()
        .or_else(|| replaces.map(|built| built.title.to_owned()));
    let layout = meta
        .layout
        .clone()
        .or_else(|| replaces.map(|built| built.layout.to_owned()));
    let place = meta.nav.or(replaces.map(|_| position));
    Planned {
        name: replaces.map(|built| built.name),
        url: page.url.clone(),
        description: meta.description.clone(),
        layout: layout.unwrap_or_else(|| theme::LAYOUT.to_owned()),
        nav: place.map(|at| (at, title.clone().unwrap_or_else(|| page.url.clone()))),
        title,
        body: Body::Own(page.source.clone(), page.kind, page.body.clone()),
    }
}

/// The built-in pages among `planned` (or the user's in their place), by
/// name, and their addresses.
pub(super) fn addresses(planned: &[Planned]) -> std::collections::BTreeMap<&'static str, String> {
    let named = planned
        .iter()
        .filter_map(|page| Some((page.name?, page.url.clone())));
    named.collect()
}

/// The menu for the page at `url`: `[site] nav`, else every planned page
/// with a place, in order.
pub(super) fn nav(planned: &[Planned], site: &SiteSettings, url: &str) -> Vec<NavItem> {
    let item = |label: &str, link: &str| NavItem {
        label: label.to_owned(),
        url: link.to_owned(),
        current: link == url || (link != "/" && link.ends_with('/') && url.starts_with(link)),
    };
    if !site.nav.is_empty() {
        return site
            .nav
            .iter()
            .map(|link| item(&link.label, &link.url))
            .collect();
    }
    let mut placed: Vec<(u32, &str, &str)> = planned
        .iter()
        .filter_map(|page| {
            page.nav
                .as_ref()
                .map(|(at, label)| (*at, label.as_str(), page.url.as_str()))
        })
        .collect();
    placed.sort_by_key(|(at, _, _)| *at);
    placed
        .into_iter()
        .map(|(_, label, link)| item(label, link))
        .collect()
}

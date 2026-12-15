//! `vitae site build`: a static website from the data folder. The built-in
//! theme ([`theme`]) has pages for the sections (home, research, teaching,
//! service, projects, news, the CV with its PDFs); the pages in
//! `<data>/site/pages/` ([`pages`]) add to them or take their place,
//! Markdown or HTML, each a template first; `site/static/` is copied as it
//! is; and `site/templates/` replaces any file of the theme. Every page is
//! made from the public export, never from `private.yml`, and a build that
//! would publish one of its values fails ([`write`](mod@write)).
//! [`init`] starts a site, [`serve`] previews one while you edit, and
//! [`workflow`] publishes one with GitHub Pages.

pub mod icons;
pub mod init;
pub mod markdown;
pub mod pages;
mod plan;
pub mod serve;
pub mod settings;
pub mod theme;
pub mod workflow;
pub mod write;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use minijinja::value::Serde;
use minijinja::{Environment, Value, context};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::export::{self, Export};
use crate::hooks::{Event, HookEvent};
use crate::model::employment::SiteRole;
use crate::render::{self, Format, Language, TEMPLATE_DIR, view};
use crate::store::{Loaded, Store};
use pages::Kind;
use plan::{Body, Planned};
use settings::{STATIC_DIR, SiteSettings, Social, TEMPLATES_DIR, site_path};
use theme::{CUSTOM_CSS, SITEMAP, SITEMAP_TEMPLATE, STYLESHEET, STYLESHEET_TEMPLATE};
use write::{Files, Written};

/// Where vitae lives: the footer's credit links to it, and the Pages
/// workflow installs vitae from it.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// How to build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Render the PDFs `[site] pdfs` names (LaTeX is slow; a preview may
    /// leave them out).
    pub pdfs: bool,
    /// The current year, for the CVs and the footer.
    pub year: i32,
}

impl Options {
    /// A build this year, with or without the PDFs.
    #[must_use]
    pub fn now(pdfs: bool) -> Self {
        Self {
            pdfs,
            year: crate::date::this_year(),
        }
    }
}

/// A site rendered in memory, checked, and not yet written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    /// Every file, by its path in the site.
    pub files: Files,
    /// The pages, by address.
    pub pages: Vec<String>,
}

/// What a build made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Built {
    /// The folder it wrote.
    pub out: PathBuf,
    /// The pages, by address.
    pub pages: Vec<String>,
    /// What changed in the folder.
    pub written: Written,
}

impl Built {
    /// The `site` hook event, when the build changed the folder.
    #[must_use]
    pub fn event(&self) -> Option<Event> {
        self.written
            .any()
            .then(|| Event::wrote(HookEvent::Site, &self.out))
    }
}

/// A page a build makes, as `site_pages` lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PageInfo {
    /// Where it is served.
    pub url: String,
    /// Its title.
    pub title: Option<String>,
    /// The built-in page it is, or takes the place of, by name.
    pub built_in: Option<&'static str>,
    /// The user's file it comes from (`site/pages/lab.md`), or none for a
    /// page of the theme.
    pub source: Option<String>,
    /// Its place in the default menu (which `[site] nav` replaces).
    pub menu: Option<u32>,
}

/// The pages a build of `store`'s site would make, in the order it makes
/// them: the built-in ones there is data for (or the user's in their
/// place), the user's others, and the not-found page.
///
/// # Errors
///
/// When a page in `site/pages/` cannot be read, or two are served at one
/// address.
pub fn list_pages(store: &Store, loaded: &Loaded) -> Result<Vec<PageInfo>> {
    let (public, data) = public(loaded);
    let planned = plan::plan(store, &public.settings.site, &data)?;
    let info = |page: &Planned| PageInfo {
        url: page.url.clone(),
        title: page.title.clone(),
        built_in: page.name,
        source: match &page.body {
            Body::Own(source, _, _) => Some(pages::source_path(source)),
            Body::Theme(_) | Body::Empty => None,
        },
        menu: page.nav.as_ref().map(|(place, _)| *place),
    };
    Ok(planned.iter().map(info).collect())
}

/// What the website may show of `loaded` ([`export::public`]), and its
/// export: the data every page is made from.
fn public(loaded: &Loaded) -> (Loaded, Export) {
    let public = Loaded {
        cv: export::public(&loaded.cv, &loaded.settings),
        settings: loaded.settings.clone(),
        problems: Vec::new(),
    };
    let data = export::export(&public.cv, &public.settings);
    (public, data)
}

/// Builds the site of `store`'s data folder into `out` (its `[site] out` is
/// [`SiteSettings::out_dir`]).
///
/// # Errors
///
/// As [`render_site`], and when the output folder cannot be written (or
/// holds files vitae did not write).
pub fn build(store: &Store, loaded: &Loaded, options: &Options, out: &Path) -> Result<Built> {
    let site = render_site(store, loaded, options)?;
    // Builds that overlap (a hook's beside an assistant's) would interleave
    // their manifests; the slow render above stays outside the lock.
    let lock = store.lock()?;
    let written = write::sync(out, &site.files)?;
    drop(lock);
    Ok(Built {
        out: out.to_path_buf(),
        pages: site.pages,
        written,
    })
}

/// The site of `store`'s data folder, in memory: every page and PDF made
/// from what the website may show ([`export::public`]), and checked to hold
/// no value of `private.yml` the export does not.
///
/// # Errors
///
/// When a page, its front matter or a template fails, a PDF cannot be
/// made, or a page would publish a value from `private.yml`.
pub fn render_site(store: &Store, loaded: &Loaded, options: &Options) -> Result<Site> {
    let (public, data) = public(loaded);
    let site = render_files(store, &public, options, &data)?;
    let private = store.load_private()?;
    let secrets = private
        .as_ref()
        .map_or_else(Vec::new, crate::model::Private::values);
    let public = export::to_json(&data)?;
    write::check_private(&site.files, &secrets, &public)?;
    Ok(site)
}

/// Every file of the site, in memory, and the pages' addresses: the static
/// files, the PDFs, the pages, the stylesheet and the sitemap.
fn render_files(store: &Store, loaded: &Loaded, options: &Options, data: &Export) -> Result<Site> {
    let mut files = Files::new();
    write::add_static(&store.path(&site_path(STATIC_DIR)), &mut files)?;
    let planned = plan::plan(store, &loaded.settings.site, data)?;
    let has_cv = planned.iter().any(|page| page.name == Some(theme::CV));
    let pdfs = if options.pdfs && has_cv {
        pdf_files(store, loaded, options.year, &mut files)?
    } else {
        Vec::new()
    };
    let env = environment(store)?;
    let mut site = site_view(loaded, data, options.year, files.contains_key(CUSTOM_CSS));
    site.pages = plan::addresses(&planned);
    let shared = Shared::new(&env, site, data, cv_document(loaded, options.year), pdfs);
    for page in &planned {
        let html = render_page(&shared, page, &planned, &loaded.settings.site)?;
        insert(&mut files, pages::file_for(&page.url), html.into_bytes())?;
    }
    let css = stylesheet(&env, loaded)?;
    insert(&mut files, STYLESHEET.to_owned(), css.into_bytes())?;
    if let Some(sitemap) = sitemap(&env, &shared.site, &planned)? {
        insert(&mut files, SITEMAP.to_owned(), sitemap.into_bytes())?;
    }
    let pages = planned.into_iter().map(|page| page.url).collect();
    Ok(Site { files, pages })
}

/// The template environment of `store`'s site: its `site/templates/`, then
/// the data folder's `templates/`, over the built-in theme.
fn environment(store: &Store) -> Result<Environment<'static>> {
    let overrides = vec![
        store.path(&site_path(TEMPLATES_DIR)),
        store.path(TEMPLATE_DIR),
    ];
    theme::environment(overrides).map_err(|err| Error::format(settings::DIR, err))
}

/// What every page of a build is filled in with.
struct Shared<'a> {
    /// The template environment.
    env: &'a Environment<'static>,
    /// The site's settings, settled.
    site: SiteView,
    /// The public export.
    data: Value,
    /// The long CV, for the CV page.
    cv: Value,
    /// The PDFs on the CV page.
    pdfs: Vec<PdfLink>,
    /// Who the site is about, in JSON-LD, for the home page.
    jsonld: String,
}

impl<'a> Shared<'a> {
    /// What every page of a build is filled in with: `env`, the site
    /// (`site`), the public data (`data`), the long CV (`cv`) and the PDFs.
    fn new(
        env: &'a Environment<'static>,
        site: SiteView,
        data: &Export,
        cv: view::Document,
        pdfs: Vec<PdfLink>,
    ) -> Self {
        Self {
            env,
            jsonld: person_jsonld(&site, data),
            site,
            data: Value::from(Serde(data)),
            cv: Value::from(Serde(cv)),
            pdfs,
        }
    }
}

/// The site as templates see it (`site`).
#[derive(Clone, Debug, Serialize)]
struct SiteView {
    /// Its title: `[site] title`, else the profile's name.
    title: String,
    /// The person's name.
    name: String,
    /// The name with its suffix (`Ada Example, Ph.D.`).
    full_name: String,
    /// Its own address.
    url: Option<String>,
    /// A sentence about it.
    description: Option<String>,
    /// The photo, as `[site] photo` gives it.
    photo: Option<String>,
    /// The photo's full address, for link previews.
    photo_url: Option<String>,
    /// The footer's links.
    social: Vec<Social>,
    /// Whether the footer says "Built with vitae".
    credit: bool,
    /// The names to bold in author lists.
    self_names: Vec<String>,
    /// The year, for the footer.
    year: i32,
    /// What made it (`vitae 0.1.0`).
    generator: &'static str,
    /// The address of the theme's stylesheet.
    stylesheet: String,
    /// The address of `site/static/css/custom.css`, when it is there.
    custom_css: Option<String>,
    /// The current positions' website roles (`site_role`).
    roles: Vec<SiteRole>,
    /// Where vitae lives, for the footer's credit.
    repository: &'static str,
    /// The built-in pages the site has, by name, and their addresses, so a
    /// page can link to one (`site.pages.research`).
    pages: BTreeMap<&'static str, String>,
}

/// A PDF on the CV page (`pdfs`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct PdfLink {
    /// What the link says (`Long CV`).
    label: String,
    /// Where the PDF is.
    url: String,
}

/// The page `page`, filled in and put in its layout.
fn render_page(
    shared: &Shared<'_>,
    page: &Planned,
    planned: &[Planned],
    site: &SiteSettings,
) -> Result<String> {
    let view = context! {
        title => page.title.clone(),
        description => page.description.clone(),
        url => page.url.clone(),
    };
    let base = context! {
        site => Value::from(Serde(&shared.site)),
        nav => Value::from(Serde(plan::nav(planned, site, &page.url))),
        data => shared.data.clone(),
        cv => shared.cv.clone(),
        pdfs => Value::from(Serde(&shared.pdfs)),
        page => view.clone(),
        jsonld => (page.name == Some(theme::HOME)).then(|| Value::from_safe_string(shared.jsonld.clone())),
    };
    let content = body(shared.env, &page.body, &base)?;
    let with_content = context! { page => context! { content => Value::from_safe_string(content), ..view }, ..base };
    fill(
        shared.env,
        &Language::Html.template_file(&page.layout),
        with_content,
    )
}

/// The template `file` of the site, filled in with `ctx`.
fn fill(env: &Environment<'static>, file: &str, ctx: Value) -> Result<String> {
    let template = env
        .get_template(file)
        .map_err(|err| template_error(file, &err))?;
    template
        .render(ctx)
        .map_err(|err| template_error(file, &err))
}

/// A page's body as HTML: its template filled in with `ctx`, then, for
/// Markdown, made HTML.
fn body(env: &Environment<'static>, body: &Body, ctx: &Value) -> Result<String> {
    match body {
        Body::Empty => Ok(String::new()),
        Body::Theme(name) => fill(env, &Language::Html.template_file(name), ctx.clone()),
        Body::Own(source, kind, text) => {
            let name = pages::source_path(source);
            let filled = env
                .render_named_str(&name, text, ctx)
                .map_err(|err| Error::format(&name, err))?;
            Ok(match kind {
                Kind::Markdown => markdown::to_html(&filled),
                Kind::Html => filled,
            })
        }
    }
}

/// The sitemap, when the site has an address (`[site] url`): every page but
/// the not-found one.
fn sitemap(
    env: &Environment<'static>,
    site: &SiteView,
    planned: &[Planned],
) -> Result<Option<String>> {
    if site.url.is_none() {
        return Ok(None);
    }
    let urls: Vec<String> = planned
        .iter()
        .filter(|page| page.url != theme::NOT_FOUND.url)
        .map(|page| page.url.clone())
        .collect();
    let ctx = context! { site => Value::from(Serde(site)), urls };
    fill(env, SITEMAP_TEMPLATE, ctx).map(Some)
}

/// Who the site is about, as schema.org's `Person` in JSON-LD for the home
/// page: the name, address, photo, description, current roles and where,
/// degrees' schools, interests, and the profiles elsewhere. `<`, `>` and `&`
/// are written as `\u` escapes, so no value can close the script tag.
fn person_jsonld(site: &SiteView, data: &Export) -> String {
    let roles = &site.roles;
    let organization = |name: &str, kind: &str| serde_json::json!({"@type": kind, "name": name});
    let mut same_as: Vec<String> = site.social.iter().map(|s| s.url.clone()).collect();
    same_as.extend(
        data.profile
            .orcid_url()
            .filter(|orcid| !same_as.contains(orcid)),
    );
    let person = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "Person",
        "name": site.name,
        "honorificSuffix": data.profile.suffix,
        "url": site.url,
        "image": site.photo_url,
        "description": site.description,
        "jobTitle": roles.iter().map(|r| &r.title).collect::<Vec<_>>(),
        "worksFor": roles.iter().map(|r| organization(&r.org, "Organization")).collect::<Vec<_>>(),
        "alumniOf": data.profile.education.iter().map(|d| organization(&d.school, "CollegeOrUniversity")).collect::<Vec<_>>(),
        "knowsAbout": data.profile.interests,
        "sameAs": same_as,
    });
    person
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
}

/// The site's stylesheet, in `[style]`'s colours.
fn stylesheet(env: &Environment<'static>, loaded: &Loaded) -> Result<String> {
    let style = Value::from(Serde(loaded.settings.style.resolve()));
    fill(env, STYLESHEET_TEMPLATE, context! { style })
}

/// The PDFs `[site] pdfs` names, added to `files` under `cv/`, and the
/// links to them.
fn pdf_files(store: &Store, loaded: &Loaded, year: i32, files: &mut Files) -> Result<Vec<PdfLink>> {
    let mut links = Vec::new();
    for template in &loaded.settings.site.pdfs {
        let options = render::Options {
            year,
            ..render::Options::new(template, Format::Pdf, false)
        };
        let source = render::to_source(store, loaded, &options)?;
        let bytes = Format::Pdf.finish(&source, store.data_time())?;
        let stem = options.stem(&loaded.cv.profile.name, &loaded.settings.style);
        let file = format!("cv/{stem}.pdf");
        links.push(PdfLink {
            label: pdf_label(template),
            url: format!("/{file}"),
        });
        insert(files, file, bytes)?;
    }
    Ok(links)
}

/// What a link to the PDF of `template` says.
fn pdf_label(template: &str) -> String {
    match template {
        "long" => "Curriculum Vitae".to_owned(),
        "short" => "Short CV".to_owned(),
        "resume" => "Résumé".to_owned(),
        other => other.to_owned(),
    }
}

/// The long CV, as the CV page shows it: no contact details.
fn cv_document(loaded: &Loaded, year: i32) -> view::Document {
    let style = loaded.settings.style.resolve();
    view::document(&view::Inputs {
        cv: &loaded.cv,
        settings: &loaded.settings,
        form: crate::model::custom::Form::Long,
        year,
        private: None,
        style: &style,
        period: crate::date::Period::default(),
        only: &[],
    })
}

/// The site as templates see it.
fn site_view(loaded: &Loaded, data: &Export, year: i32, custom_css: bool) -> SiteView {
    let site = &loaded.settings.site;
    let profile = &data.profile;
    let full_name = match &profile.suffix {
        Some(suffix) => format!("{}, {suffix}", profile.name),
        None => profile.name.clone(),
    };
    let url = site.url.as_ref().map(|url| url.trim_end_matches('/'));
    SiteView {
        title: site.title.clone().unwrap_or_else(|| profile.name.clone()),
        name: profile.name.clone(),
        full_name,
        url: url.map(str::to_owned),
        description: site.description.clone(),
        photo: site.photo.clone(),
        photo_url: full_address(url, site.photo.as_deref()),
        social: site.social.clone(),
        credit: site.credit,
        self_names: loaded.settings.cv.self_names.clone(),
        year,
        generator: export::GENERATOR,
        stylesheet: format!("/{STYLESHEET}"),
        custom_css: custom_css.then(|| format!("/{CUSTOM_CSS}")),
        roles: current_roles(data),
        repository: REPOSITORY,
        pages: BTreeMap::new(),
    }
}

/// The website roles of the positions that have not ended.
fn current_roles(data: &Export) -> Vec<SiteRole> {
    let current = data.employment.iter().filter(|p| p.is_current());
    current.filter_map(|p| p.site_role.clone()).collect()
}

/// `link` as a full address: a path on the site joined to the site's
/// address `base` (with no `/` at its end) when it has one, anything else
/// as it is.
fn full_address(base: Option<&str>, link: Option<&str>) -> Option<String> {
    match (base, link) {
        (Some(base), Some(path)) if path.starts_with('/') => Some(format!("{base}{path}")),
        (_, link) => link.map(str::to_owned),
    }
}

/// Adds `bytes` to `files` at `path`, unless something is there already (a
/// file in `site/static/` where the theme writes a page, say), even in
/// another case, which macOS and Windows take for the same file.
fn insert(files: &mut Files, path: String, bytes: Vec<u8>) -> Result<()> {
    if files.keys().any(|taken| taken.eq_ignore_ascii_case(&path)) {
        return Err(Error::Usage(format!(
            "two things would be written to {path}: a file in {}/ and a page or the theme's own",
            site_path(STATIC_DIR)
        )));
    }
    files.insert(path, bytes);
    Ok(())
}

/// A template error, naming the template (minijinja's message says which
/// file it was in, when one includes or extends another).
fn template_error(file: &str, err: &minijinja::Error) -> Error {
    Error::format(file, err)
}

#[cfg(test)]
mod tests;

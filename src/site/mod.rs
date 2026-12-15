//! `vitae site build`: a static website from the data folder. The built-in
//! theme ([`theme`]) has pages for the sections (home, research, teaching,
//! service, projects, news, the CV with its PDFs); the pages in
//! `<data>/site/pages/` ([`pages`]) add to them or take their place,
//! Markdown or HTML, each a template first; `site/static/` is copied as it
//! is; and `site/templates/` replaces any file of the theme. Every page is
//! made from the public export, never from `private.yml`, and a build that
//! would publish one of its values fails ([`write`](mod@write)).

pub mod markdown;
pub mod pages;
mod plan;
pub mod settings;
pub mod theme;
pub mod write;

use std::path::{Path, PathBuf};

use minijinja::value::Serde;
use minijinja::{Environment, Value, context};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::export::{self, Export};
use crate::render::{self, Format, TEMPLATE_DIR, view};
use crate::store::{Loaded, Store};
use pages::Kind;
use plan::{Body, Planned};
use settings::{SiteSettings, Social};
use write::{Files, Written};

/// How to build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Where to write the site; `[site] out` in the data folder when `None`.
    pub out: Option<PathBuf>,
    /// Render the PDFs `[site] pdfs` names (LaTeX is slow; a preview may
    /// leave them out).
    pub pdfs: bool,
    /// The current year, for the CVs and the footer.
    pub year: i32,
}

/// What a build made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// The folder it wrote.
    pub out: PathBuf,
    /// The pages, by address.
    pub pages: Vec<String>,
    /// What changed in the folder.
    pub written: Written,
}

/// Builds the site of `store`'s data folder into `options.out` (or its
/// `[site] out`).
///
/// # Errors
///
/// When a page, its front matter or a template fails, a PDF cannot be
/// made, a page would publish a value from `private.yml`, or the output
/// folder cannot be written (or holds files vitae did not write).
pub fn build(store: &Store, loaded: &Loaded, options: &Options) -> Result<Built> {
    let out = options
        .out
        .clone()
        .unwrap_or_else(|| store.path(&loaded.settings.site.out));
    // Every page and PDF is made from what the website may show.
    let public = Loaded {
        cv: export::public(&loaded.cv),
        settings: loaded.settings.clone(),
        problems: Vec::new(),
    };
    let data = export::export(&public.cv, &public.settings);
    let (files, pages) = render(store, &public, options, &data)?;
    let private = store.load_private()?;
    let secrets = private
        .as_ref()
        .map_or_else(Vec::new, crate::model::Private::values);
    let public = crate::fsutil::json_text(&data, "the export")?;
    write::check_private(&files, &secrets, &public)?;
    let written = write::sync(&out, &files)?;
    Ok(Built {
        out,
        pages,
        written,
    })
}

/// Every file of the site, in memory, and the pages' addresses: the static
/// files, the PDFs, the pages and the stylesheet.
fn render(
    store: &Store,
    loaded: &Loaded,
    options: &Options,
    data: &Export,
) -> Result<(Files, Vec<String>)> {
    let mut files = Files::new();
    write::add_static(&store.path(&site_path("static")), &mut files)?;
    let pdfs = if options.pdfs {
        pdf_files(store, loaded, options.year, &mut files)?
    } else {
        Vec::new()
    };
    let planned = plan::plan(store, &loaded.settings.site, data)?;
    let env = environment(store)?;
    let custom_css = files.contains_key("css/custom.css");
    let site = site_view(loaded, data, options.year, custom_css);
    let shared = Shared {
        env: &env,
        jsonld: person_jsonld(&site, data),
        site,
        data: Value::from(Serde(data)),
        cv: Value::from(Serde(cv_document(loaded, options.year))),
        pdfs,
    };
    for page in &planned {
        let html = render_page(&shared, page, &planned, &loaded.settings.site)?;
        insert(&mut files, pages::file_for(&page.url), html.into_bytes())?;
    }
    let css = stylesheet(&env, loaded)?;
    insert(&mut files, "css/site.css".to_owned(), css.into_bytes())?;
    if let Some(sitemap) = sitemap(&env, &shared.site, &planned)? {
        insert(&mut files, "sitemap.xml".to_owned(), sitemap.into_bytes())?;
    }
    Ok((files, planned.into_iter().map(|page| page.url).collect()))
}

/// `rel` inside the data folder's `site/` (`static`, `templates`, `pages`).
fn site_path(rel: &str) -> String {
    format!("{}/{rel}", settings::DIR)
}

/// The template environment of `store`'s site: its `site/templates/`, then
/// the data folder's `templates/`, over the built-in theme.
fn environment(store: &Store) -> Result<Environment<'static>> {
    let overrides = vec![
        store.path(&site_path("templates")),
        store.path(TEMPLATE_DIR),
    ];
    theme::environment(overrides).map_err(|err| Error::format(Path::new(settings::DIR), err))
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
    /// Whether `site/static/css/custom.css` is there to link.
    custom_css: bool,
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
    let has = |url: &str| planned.iter().any(|p| p.url == url);
    let view = context! {
        title => page.title.clone(),
        description => page.description.clone(),
        url => page.url.clone(),
        has_research => has("/research/"),
        has_news => has("/news/"),
    };
    let base = context! {
        site => Value::from(Serde(&shared.site)),
        nav => Value::from(Serde(plan::nav(planned, site, &page.url))),
        data => shared.data.clone(),
        cv => shared.cv.clone(),
        pdfs => Value::from(Serde(&shared.pdfs)),
        page => view.clone(),
        jsonld => (page.url == "/").then(|| Value::from_safe_string(shared.jsonld.clone())),
    };
    let content = body(shared.env, &page.body, &base)?;
    let with_content = context! { page => context! { content => Value::from_safe_string(content), ..view }, ..base };
    fill(
        shared.env,
        &theme::template_file(&page.layout),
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
        Body::Theme(name) => fill(env, &theme::template_file(name), ctx.clone()),
        Body::Own(source, kind, text) => {
            let name = site_path(&format!("{}/{source}", pages::DIR));
            let filled = env
                .render_named_str(&name, text, ctx)
                .map_err(|err| Error::format(Path::new(&name), err))?;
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
    fill(env, "sitemap.xml.j2", ctx).map(Some)
}

/// Who the site is about, as schema.org's `Person` in JSON-LD for the home
/// page: the name, address, photo, description, current roles and where,
/// degrees' schools, interests, and the profiles elsewhere. `<`, `>` and `&`
/// are written as `\u` escapes, so no value can close the script tag.
fn person_jsonld(site: &SiteView, data: &Export) -> String {
    let current = data.employment.iter().filter(|p| p.end.is_none());
    let roles: Vec<_> = current.filter_map(|p| p.site_role.as_ref()).collect();
    let organization = |name: &str, kind: &str| serde_json::json!({"@type": kind, "name": name});
    let mut same_as: Vec<String> = site.social.iter().map(|s| s.url.clone()).collect();
    same_as.extend(
        data.profile
            .orcid
            .iter()
            .map(|id| format!("https://orcid.org/{id}")),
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
    fill(env, "site.css.j2", context! { style })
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
    let photo_url = match (&site.url, &site.photo) {
        (Some(base), Some(photo)) if photo.starts_with('/') => {
            Some(format!("{}{photo}", base.trim_end_matches('/')))
        }
        (_, photo) => photo.clone(),
    };
    SiteView {
        title: site.title.clone().unwrap_or_else(|| profile.name.clone()),
        name: profile.name.clone(),
        full_name,
        url: site
            .url
            .as_ref()
            .map(|url| url.trim_end_matches('/').to_owned()),
        description: site.description.clone(),
        photo: site.photo.clone(),
        photo_url,
        social: site.social.clone(),
        credit: site.credit,
        self_names: loaded.settings.cv.self_names.clone(),
        year,
        generator: export::GENERATOR,
        custom_css,
    }
}

/// Adds `bytes` to `files` at `path`, unless something is there already (a
/// file in `site/static/` where the theme writes a page, say).
fn insert(files: &mut Files, path: String, bytes: Vec<u8>) -> Result<()> {
    if files.contains_key(&path) {
        return Err(Error::Usage(format!(
            "two things would be written to {path}: a file in {}/static/ and a page or the theme's own",
            settings::DIR
        )));
    }
    files.insert(path, bytes);
    Ok(())
}

/// A template error, naming the template (minijinja's message says which
/// file it was in, when one includes or extends another).
fn template_error(file: &str, err: &minijinja::Error) -> Error {
    Error::format(Path::new(file), err)
}

#[cfg(test)]
mod tests;

//! The built-in theme: its pages, and the template environment every page
//! of a site is filled in with. The theme's files are HTML templates among
//! [`crate::render::html::BUILT_IN`] (`layout`, `home`, `site.css`,
//! `sitemap.xml`, `pages/…`, `partials/…`); a file of the same name in
//! `site/templates/` (or the data folder's `templates/`) replaces one.

use std::path::PathBuf;

use minijinja::value::Serde;
use minijinja::{Environment, Value};

use crate::cite;
use crate::date::{Date, span_label};
use crate::export::Export;
use crate::render::html;

/// A page the theme builds without a file of the user's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltInPage {
    /// Its name, as `[site] hide` takes it.
    pub name: &'static str,
    /// Where it is served.
    pub url: &'static str,
    /// Its title, and its label in the menu.
    pub title: &'static str,
    /// The template of its body, or `None` for a page that is only its
    /// layout (the home page).
    pub body: Option<&'static str>,
    /// The layout it goes in.
    pub layout: &'static str,
}

/// The layout every page goes in unless it names another.
pub const LAYOUT: &str = "layout";

/// The built-in home page's name (and its layout's).
pub const HOME: &str = "home";

/// Where the theme's stylesheet is written in the site.
pub const STYLESHEET: &str = "css/site.css";

/// The template of the stylesheet.
pub const STYLESHEET_TEMPLATE: &str = "site.css.j2";

/// Where a stylesheet of the user's own goes in `site/static/`, linked
/// after the theme's when it is there.
pub const CUSTOM_CSS: &str = "css/custom.css";

/// Where the sitemap is written, when the site has an address.
pub const SITEMAP: &str = "sitemap.xml";

/// The template of the sitemap.
pub const SITEMAP_TEMPLATE: &str = "sitemap.xml.j2";

/// The name of the CV page: the long CV as a web page, and its PDFs.
pub const CV: &str = "cv";

/// The built-in pages a site has only when `[site] show` names them: the
/// CV page (and so its PDFs), since a whole site is a CV already.
pub const OPT_IN: [&str; 1] = [CV];

/// The built-in pages, in menu order.
pub const PAGES: [BuiltInPage; 7] = [
    page(HOME, "/", "About", None, HOME),
    page(
        "research",
        "/research/",
        "Research",
        Some("pages/research"),
        LAYOUT,
    ),
    page(
        "teaching",
        "/teaching/",
        "Teaching",
        Some("pages/teaching"),
        LAYOUT,
    ),
    page(
        "service",
        "/service/",
        "Service",
        Some("pages/service"),
        LAYOUT,
    ),
    page(
        "projects",
        "/projects/",
        "Projects",
        Some("pages/projects"),
        LAYOUT,
    ),
    page("news", "/news/", "News", Some("pages/news"), LAYOUT),
    page(CV, "/cv/", "CV", Some("pages/cv"), LAYOUT),
];

/// The page a host serves for an address the site does not have; never in
/// the menu.
pub const NOT_FOUND: BuiltInPage = page("404", "/404.html", "Not Found", Some("pages/404"), LAYOUT);

/// A built-in page.
const fn page(
    name: &'static str,
    url: &'static str,
    title: &'static str,
    body: Option<&'static str>,
    layout: &'static str,
) -> BuiltInPage {
    BuiltInPage {
        name,
        url,
        title,
        body,
        layout,
    }
}

impl BuiltInPage {
    /// Whether `data` has anything for the page to show.
    #[must_use]
    pub fn has_content(&self, data: &Export) -> bool {
        match self.name {
            "research" => !data.publications.is_empty() || !data.presentations.talks.is_empty(),
            "teaching" => !data.teaching.is_empty(),
            "service" => data.service.iter().any(|group| !group.roles.is_empty()),
            "projects" => !data.projects.is_empty(),
            "news" => !data.news.is_empty(),
            _ => true,
        }
    }
}

/// The template environment of a site: HTML, with `overrides` (the site's
/// `templates/`, then the data folder's) over the built-in theme, and the
/// filters and functions a page needs for dates and publications.
///
/// # Errors
///
/// When the environment cannot be set up (it always can).
pub fn environment(overrides: Vec<PathBuf>) -> Result<Environment<'static>, minijinja::Error> {
    let mut env = html::layered(overrides)?;
    env.add_filter("date", |value: Value| {
        read_date(&value).map_or_else(|| value.to_string(), Date::long)
    });
    env.add_filter("year", |value: Value| {
        read_date(&value).map_or_else(|| value.to_string(), |date| date.year().to_string())
    });
    env.add_function("span", span);
    env.add_function("authors", |names: Vec<String>, own: Vec<String>| {
        Value::from(Serde(cite::authors(&names, &own)))
    });
    env.add_function("publication_link", publication_link);
    env.add_function("icon", |name: String| {
        super::icons::svg(&name).map(Value::from_safe_string)
    });
    Ok(env)
}

/// The `publication_link` function: where a publication of the export
/// links, as the CVs link it ([`cite::link`]).
#[expect(
    clippy::needless_pass_by_value,
    reason = "minijinja passes function arguments by value"
)]
fn publication_link(publication: Value) -> Option<String> {
    let text = |name: &str| {
        let value = publication.get_attr(name).ok()?;
        value.as_str().map(str::to_owned)
    };
    cite::link(text("doi").as_deref(), text("url").as_deref())
}

/// The `span` function: the years from `start` to `end`, as the CVs write
/// them (`2019 – Current` while there is no end).
#[expect(
    clippy::needless_pass_by_value,
    reason = "minijinja passes function arguments by value"
)]
fn span(start: Value, end: Option<Value>) -> String {
    match read_date(&start) {
        Some(from) => span_label(from, end.as_ref().and_then(read_date)),
        None => start.to_string(),
    }
}

/// `value` as a date, when it is one (`2025-07`, `2025`, `Fall 2024`).
fn read_date(value: &Value) -> Option<Date> {
    Date::parse(&value.to_string()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_makes_a_built_in_page() {
        let made = page("x", "/x/", "X", None, "layout");
        assert_eq!(
            (made.name, made.url, made.body, made.layout),
            ("x", "/x/", None, "layout")
        );
    }

    #[test]
    fn test_pages_are_served_where_a_page_may_be() {
        for page in PAGES.iter().chain([&NOT_FOUND]) {
            assert_eq!(
                crate::site::pages::permalink(page.url).as_deref(),
                Ok(page.url)
            );
        }
    }

    #[test]
    fn test_has_content_follows_the_data() {
        let empty = crate::export::export(
            &crate::model::Cv::default(),
            &crate::config::Settings::default(),
        );
        let shown: Vec<&str> = PAGES
            .iter()
            .filter(|p| p.has_content(&empty))
            .map(|p| p.name)
            .collect();
        assert_eq!(shown, ["home", "cv"]);
        let cv = crate::model::Cv {
            talks: vec![crate::testing::talk("t", "On Talks", "2025")],
            ..crate::model::Cv::default()
        };
        let talks = crate::export::export(&cv, &crate::config::Settings::default());
        let research = PAGES.iter().find(|p| p.name == "research").unwrap();
        assert!(research.has_content(&talks));
    }

    #[test]
    fn test_environment_date_filters_read_any_date_and_pass_the_rest() {
        let env = environment(Vec::new()).unwrap();
        let render = |source: &str, value: Value| {
            env.render_str(source, minijinja::context! { d => value })
                .unwrap()
        };
        assert_eq!(
            render("{{ d | date }}", Value::from("2025-07")),
            "July 2025"
        );
        assert_eq!(render("{{ d | date }}", Value::from(2024)), "2024");
        assert_eq!(render("{{ d | year }}", Value::from("2026-11-04")), "2026");
        assert_eq!(render("{{ d | date }}", Value::from("soon")), "soon");
        assert_eq!(render("{{ d | date }}", Value::from("<b>")), "&lt;b&gt;");
    }

    #[test]
    fn test_environment_span_writes_years_as_the_cvs_do() {
        let env = environment(Vec::new()).unwrap();
        let render = |source: &str| env.render_str(source, ()).unwrap();
        assert_eq!(render("{{ span(2019) }}"), "2019 – Current");
        assert_eq!(render("{{ span('2013', 2019) }}"), "2013 – 2019");
        assert_eq!(render("{{ span('soon') }}"), "soon");
    }

    #[test]
    fn test_environment_lists_authors_and_links_publications_as_the_cvs_do() {
        let env = environment(Vec::new()).unwrap();
        let render = |source: &str| {
            let pub_ = minijinja::context! { doi => "10.1/x", url => "https://example.org/p" };
            let bare = minijinja::context! { url => "https://example.org/p" };
            env.render_str(source, minijinja::context! { pub_, bare })
                .unwrap()
        };
        assert_eq!(
            render("{{ authors(['A', 'Me', 'B <i>'], ['Me']) | rich }}"),
            "A, <strong>Me</strong>, and B &lt;i&gt;"
        );
        assert_eq!(
            render("{{ publication_link(pub_) }}"),
            "https://doi.org/10.1/x"
        );
        assert_eq!(
            render("{{ publication_link(bare) }}"),
            "https://example.org/p"
        );
        assert_eq!(
            render("{{ publication_link({}) }}"),
            "",
            "none prints nothing"
        );
    }

    #[test]
    fn test_environment_has_every_theme_file() {
        let env = environment(Vec::new()).unwrap();
        let file = |name: &str| crate::render::Language::Html.template_file(name);
        let layouts = [LAYOUT, HOME].map(file);
        let bodies = PAGES
            .iter()
            .chain([&NOT_FOUND])
            .filter_map(|p| p.body)
            .map(file);
        for file in layouts
            .into_iter()
            .chain(bodies)
            .chain([STYLESHEET_TEMPLATE, SITEMAP_TEMPLATE].map(str::to_owned))
        {
            assert!(env.get_template(&file).is_ok(), "{file}");
        }
    }
}

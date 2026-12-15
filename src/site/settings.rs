//! `[site]` in `vitae.toml`: the website `vitae site build` makes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use std::path::Path;

use crate::fsutil::is_inside;
use crate::id::is_slug;
use crate::model::custom;
use crate::model::{Link, is_true, yes};
use crate::problem::Checker;
use crate::render::TEMPLATE_DIR;
use crate::site::serve::PREVIEW;
use crate::site::theme;

/// The folder, inside the data folder, that holds a site's own files:
/// `pages/`, `templates/` and `static/`.
pub const DIR: &str = "site";

/// The folder in [`DIR`] whose files are copied into the site as they are.
pub const STATIC_DIR: &str = "static";

/// The folder in [`DIR`] whose templates replace the theme's.
pub const TEMPLATES_DIR: &str = "templates";

/// Where a site is built by default, inside the data folder.
pub const OUT: &str = "out/site";

/// `rel` inside a data folder's site folder (`site/static`), relative to the
/// data folder, as messages name it.
#[must_use]
pub fn site_path(rel: &str) -> String {
    format!("{DIR}/{rel}")
}

/// The website.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SiteSettings {
    /// The site's title, in the header and the browser tab; the profile's
    /// name when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The site's own address (`https://example.org`), for canonical links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A sentence about the site, for search engines and link previews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// A photo for the header and home page: a path on the site
    /// (`/images/me.jpg`, from `site/static/`) or a web address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// The menu, in order, each a label and a url; by default the pages
    /// there are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nav: Vec<Link>,
    /// Links in the footer (a profile elsewhere, a code host).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub social: Vec<Social>,
    /// Where the site is built, relative to the data folder (and outside
    /// `site/`, `templates/` and `sections/`).
    #[serde(default = "default_out")]
    pub out: String,
    /// The CVs published as PDFs on the CV page, by template (never with
    /// contact details).
    #[serde(default = "default_pdfs")]
    pub pdfs: Vec<String>,
    /// "Built with vitae" in the footer.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub credit: bool,
    /// Built-in pages to leave out: `home`, `research`, `teaching`,
    /// `service`, `projects`, `news` or `cv`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
}

/// A link in the footer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Social {
    /// What it is (`GitHub`), for screen readers and tooltips.
    pub name: String,
    /// Where it goes: a web address.
    pub url: String,
    /// An icon's name (`github`), for a theme that draws icons; the built-in
    /// theme writes the link's name (replace its `partials/social.html.j2`
    /// to draw them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl Default for SiteSettings {
    fn default() -> Self {
        Self {
            title: None,
            url: None,
            description: None,
            photo: None,
            nav: Vec::new(),
            social: Vec::new(),
            out: default_out(),
            pdfs: default_pdfs(),
            credit: true,
            hide: Vec::new(),
        }
    }
}

/// The default for `out`.
fn default_out() -> String {
    OUT.to_owned()
}

/// The default for `pdfs`: every built-in CV.
fn default_pdfs() -> Vec<String> {
    let templates = crate::render::Language::Tex.built_in().iter();
    templates.map(|name| (*name).to_owned()).collect()
}

impl SiteSettings {
    /// The folder `out` names, in `store`'s data folder.
    #[must_use]
    pub fn out_dir(&self, store: &crate::store::Store) -> std::path::PathBuf {
        store.path(&self.out)
    }

    /// Records, in `check`, every link that is neither a web address nor
    /// (where one may be) a site path, a PDF that names no template file
    /// name could hold, and a `hide` that names no built-in page.
    pub(crate) fn check(&self, check: &mut Checker<'_>) {
        check.web_address("", "site.url", self.url.as_deref());
        check.site_link("", "site.photo", self.photo.as_deref());
        crate::model::check_links(check, "", "site.nav", &self.nav);
        for (i, social) in self.social.iter().enumerate() {
            check.non_empty("", &format!("site.social[{i}].name"), &social.name);
            check.web_address("", &format!("site.social[{i}].url"), Some(&social.url));
        }
        for name in self.pdfs.iter().filter(|name| !is_slug(name)) {
            check.error("", "site.pdfs", format!("`{name}` is not a template name"));
        }
        let pages: Vec<&str> = theme::PAGES.iter().map(|page| page.name).collect();
        for name in self
            .hide
            .iter()
            .filter(|name| !pages.contains(&name.as_str()))
        {
            let message = format!("no page `{name}`; pages are: {}", pages.join(", "));
            check.error("", "site.hide", message);
        }
        if let Err(why) = check_out(&self.out) {
            check.error("", "site.out", why);
        }
    }

    /// Whether the built-in page `name` is wanted (`hide` does not name it).
    #[must_use]
    pub fn shows(&self, name: &str) -> bool {
        !self.hide.iter().any(|hidden| hidden == name)
    }
}

/// What is wrong with `out` as a site's folder, if anything: it must be a
/// relative path inside the data folder (no `..`), and not the data folder
/// itself or a folder vitae reads (`site/`, `templates/`, `sections/`),
/// where a build would feed on its own output, nor the folder renders go
/// to (`out/`, where a CV with contact details may be) or the preview's.
/// Names are compared ignoring case, as macOS and Windows do.
fn check_out(out: &str) -> std::result::Result<(), String> {
    let lower = out.to_ascii_lowercase();
    let path = Path::new(&lower);
    if !is_inside(path) {
        return Err(format!("`{out}` must be a folder inside the data folder"));
    }
    let first = path
        .components()
        .next()
        .and_then(|part| part.as_os_str().to_str());
    if let Some(read) = first.filter(|first| [DIR, TEMPLATE_DIR, custom::DIR].contains(first)) {
        return Err(format!("`{out}` is inside {read}/, which vitae reads"));
    }
    let preview = Path::new(PREVIEW);
    if preview.starts_with(path) || path.starts_with(preview) {
        return Err(format!(
            "`{out}` holds vitae's renders or its preview; build the site into a folder \
             of its own, such as {OUT}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The problems `settings` has, as text.
    fn problems(settings: &SiteSettings) -> Vec<String> {
        crate::testing::problems(|found| settings.check(&mut Checker::new("vitae.toml", found)))
    }

    #[test]
    fn test_site_settings_default_and_parse() {
        let settings: SiteSettings = toml::from_str("").unwrap();
        assert_eq!(settings, SiteSettings::default());
        assert_eq!((settings.out.as_str(), settings.pdfs.len()), (OUT, 3));
        assert!(settings.credit && settings.shows("news"));
        let text = "title = \"T\"\ncredit = false\nhide = [\"news\"]\n\
                    [[nav]]\nlabel = \"About\"\nurl = \"/\"\n\
                    [[social]]\nname = \"GitHub\"\nurl = \"https://example.org/me\"\nicon = \"github\"\n";
        let settings: SiteSettings = toml::from_str(text).unwrap();
        assert!(!settings.credit && !settings.shows("news") && settings.shows("cv"));
        assert_eq!(settings.nav[0].url, "/");
        assert_eq!(problems(&settings), Vec::<String>::new());
    }

    #[test]
    fn test_site_settings_check_flags_bad_links_pdfs_and_pages() {
        let text = "url = \"example.org\"\nphoto = \"javascript:x\"\npdfs = [\"../long\"]\n\
                    hide = [\"blog\"]\n[[nav]]\nlabel = \"\"\nurl = \"//evil.example/\"\n\
                    [[social]]\nname = \"X\"\nurl = \"/me/\"\n";
        let settings: SiteSettings = toml::from_str(text).unwrap();
        let fields: Vec<String> = problems(&settings)
            .iter()
            .map(|p| p.split(':').next().unwrap_or_default().to_owned())
            .collect();
        let want = [
            "url",
            "photo",
            "nav[0].label",
            "nav[0].url",
            "social[0].url",
            "pdfs",
            "hide",
        ]
        .map(|field| format!("vitae.toml site.{field}"));
        assert_eq!(fields, want);
    }

    #[test]
    fn test_check_out_keeps_the_site_inside_the_data_folder() {
        for good in ["out/site", "public", "out/site/"] {
            assert_eq!(check_out(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            ".",
            "../site",
            "/var/www",
            "out/../../x",
            "site/static",
            "Site/static",
            "templates",
            "sections/x",
            "out",
            "out/",
            "OUT",
            "out/site-preview",
            "out/site-preview/x",
        ] {
            assert!(check_out(bad).is_err(), "{bad}");
        }
    }
}

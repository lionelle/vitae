//! `[site]` in `vitae.toml`: the website `vitae site build` makes.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use std::path::Path;

use crate::fsutil::is_inside;
use crate::id::is_slug;
use crate::link;
use crate::model::custom;
use crate::model::{Link, is_true, yes};
use crate::problem::Checker;
use crate::render::TEMPLATE_DIR;
use crate::site::serve::PREVIEW;
use crate::site::{icons, theme};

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
    /// contact details): the long CV unless named otherwise.
    #[serde(default = "default_pdfs")]
    pub pdfs: Vec<String>,
    /// "Built with vitae" in the footer.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub credit: bool,
    /// Built-in pages to leave out: `home`, `research`, `teaching`,
    /// `service`, `projects` or `news`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    /// Built-in pages a site has only when named here: `cv` (the CV page,
    /// with the PDFs `pdfs` names).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub show: Vec<String>,
    /// Built-in pages built as usual but left out of the menu (`projects`);
    /// `nav`, when set, is the menu instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nav_hide: Vec<String>,
    /// Publish service roles' notes, which the long CV lists under each
    /// role: on the service page, and so in `vitae export` too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub service_notes: bool,
}

/// A link in the footer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Social {
    /// What it is (`GitHub`), for screen readers and tooltips.
    pub name: String,
    /// Where it goes: a web address.
    pub url: String,
    /// Its icon: one the theme draws (`github`, `linkedin`, `scholar`,
    /// `email`, `university`), or an image of your own (`/images/orcid.svg`,
    /// from `site/static/`, or a web address). Without one the link shows
    /// its name.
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
            show: Vec::new(),
            nav_hide: Vec::new(),
            service_notes: false,
        }
    }
}

/// The default for `out`.
fn default_out() -> String {
    OUT.to_owned()
}

/// The default for `pdfs`: the long CV.
fn default_pdfs() -> Vec<String> {
    vec![crate::model::custom::Form::Long.name().to_owned()]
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
            check_icon(check, i, social.icon.as_deref());
        }
        for name in self.pdfs.iter().filter(|name| !is_slug(name)) {
            check.error("", "site.pdfs", format!("`{name}` is not a template name"));
        }
        self.check_pages(check);
        if let Err(why) = check_out(&self.out) {
            check.error("", "site.out", why);
        }
    }

    /// Records, in `check`, a `hide`, `show` or `nav_hide` that names no
    /// built-in page, and one that does nothing ([`Self::check_idle`]).
    fn check_pages(&self, check: &mut Checker<'_>) {
        let pages: Vec<&str> = theme::PAGES.iter().map(|page| page.name).collect();
        let named = [
            ("site.hide", &self.hide),
            ("site.show", &self.show),
            ("site.nav_hide", &self.nav_hide),
        ];
        for (field, names) in named {
            for name in names.iter().filter(|name| !pages.contains(&name.as_str())) {
                let message = format!("no page `{name}`; pages are: {}", pages.join(", "));
                check.error("", field, message);
            }
        }
        self.check_idle(check, &pages);
    }

    /// Records, in `check`, a `show` or `nav_hide` that does nothing: the
    /// page is there anyway, `hide` drops it, or `nav` sets the menu.
    fn check_idle(&self, check: &mut Checker<'_>, pages: &[&str]) {
        if !self.nav.is_empty() && !self.nav_hide.is_empty() {
            let message = "`nav` sets the menu, so `nav_hide` changes nothing";
            check.field_warning("", "site.nav_hide", message);
        }
        for name in self
            .show
            .iter()
            .filter(|name| pages.contains(&name.as_str()))
        {
            let message = if !theme::OPT_IN.contains(&name.as_str()) {
                format!(
                    "`{name}` is there anyway; `show` is for {}",
                    theme::OPT_IN.join(", ")
                )
            } else if self.hide.contains(name) {
                format!("`{name}` is in `hide` too, which wins")
            } else {
                continue;
            };
            check.field_warning("", "site.show", message);
        }
    }

    /// Whether the built-in page `name` stays out of the default menu.
    #[must_use]
    pub fn unlisted(&self, name: &str) -> bool {
        self.nav_hide.iter().any(|item| item == name)
    }

    /// Whether the built-in page `name` is wanted: `hide` does not name it,
    /// and `show` does if it is a page only `show` adds ([`theme::OPT_IN`]).
    #[must_use]
    pub fn shows(&self, name: &str) -> bool {
        let named = |names: &[String]| names.iter().any(|item| item == name);
        !named(&self.hide) && (!theme::OPT_IN.contains(&name) || named(&self.show))
    }
}

/// Records, in `check`, an `icon` of footer link `i` that is neither one
/// the theme draws nor an image's address.
fn check_icon(check: &mut Checker<'_>, i: usize, icon: Option<&str>) {
    let Some(icon) = icon else {
        return;
    };
    if icons::svg(icon).is_none() && !link::is_web_address(icon) && !link::is_site_path(icon) {
        let message = format!(
            "`{icon}` is neither an icon vitae draws ({}) nor an image's address",
            icons::names().join(", ")
        );
        check.error("", &format!("site.social[{i}].icon"), message);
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
        assert_eq!(
            (settings.out.as_str(), settings.pdfs.as_slice()),
            (OUT, &["long".to_owned()][..])
        );
        assert!(settings.credit && settings.shows("news"));
        let text = "title = \"T\"\ncredit = false\nhide = [\"news\"]\n\
                    [[nav]]\nlabel = \"About\"\nurl = \"/\"\n\
                    [[social]]\nname = \"GitHub\"\nurl = \"https://example.org/me\"\nicon = \"github\"\n";
        let settings: SiteSettings = toml::from_str(text).unwrap();
        assert!(!settings.credit && !settings.shows("news") && !settings.shows("cv"));
        assert_eq!(settings.nav[0].url, "/");
        assert_eq!(problems(&settings), Vec::<String>::new());
    }

    #[test]
    fn test_site_settings_check_flags_bad_links_pdfs_and_pages() {
        let text = "url = \"example.org\"\nphoto = \"javascript:x\"\npdfs = [\"../long\"]\n\
                    hide = [\"blog\"]\nshow = [\"wiki\"]\nnav_hide = [\"forum\"]\n\
                    [[nav]]\nlabel = \"\"\nurl = \"//evil.example/\"\n\
                    [[social]]\nname = \"X\"\nurl = \"/me/\"\nicon = \"myspace\"\n";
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
            "social[0].icon",
            "pdfs",
            "hide",
            "show",
            "nav_hide",
        ]
        .map(|field| format!("vitae.toml site.{field}"));
        assert_eq!(fields[..want.len()], want);
        assert_eq!(fields[want.len()..], ["warning"], "`nav` with `nav_hide`");
    }

    #[test]
    fn test_site_settings_show_warns_when_it_does_nothing() {
        let text = "show = [\"cv\", \"news\"]\nhide = [\"cv\"]\n\
                    [[social]]\nname = \"A\"\nurl = \"https://example.org/a\"\nicon = \"github\"\n\
                    [[social]]\nname = \"B\"\nurl = \"https://example.org/b\"\nicon = \"/images/b.svg\"\n";
        let settings: SiteSettings = toml::from_str(text).unwrap();
        let found = problems(&settings);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("`cv` is in `hide` too"), "{found:?}");
        assert!(
            found[1].contains("`news` is there anyway; `show` is for cv"),
            "{found:?}"
        );
        assert!(!settings.shows("cv") && settings.shows("news"));
    }

    #[test]
    fn test_site_settings_nav_hide_warns_beside_a_menu_of_your_own() {
        let text = "nav_hide = [\"projects\"]\n[[nav]]\nlabel = \"Home\"\nurl = \"/\"\n";
        let settings: SiteSettings = toml::from_str(text).unwrap();
        let found = problems(&settings);
        assert!(
            found.len() == 1 && found[0].contains("`nav` sets the menu"),
            "{found:?}"
        );
        assert!(settings.unlisted("projects") && !settings.unlisted("news"));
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

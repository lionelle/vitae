//! `vitae site init`: a data folder's website, started. It writes what a
//! site needs and never replaces a file: the home page's introduction in
//! `site/pages/index.md`, the `site/static/` and `site/templates/`
//! folders, and, when `vitae.toml` has no `[site]` table, the commented
//! `[site]` block `vitae init` writes into a new folder.

use crate::config::{SETTINGS_FILE, settings_block};
use crate::error::{Error, Result};
use crate::fsutil::read_optional;
use crate::store::Store;

use super::pages;
use super::settings::{STATIC_DIR, TEMPLATES_DIR, site_path};

/// The home page's introduction `site init` writes: the page's own text
/// shows under the photo, roles and interests.
pub const INTRO: &str = "\
---
# The home page's introduction: it shows under your photo, current roles
# and interests, above your highlighted projects and latest papers and news.
# Front matter (these lines) may set: title, description, layout, nav,
# permalink. Delete this file for the home page without an introduction.
---
Write a paragraph or two about your work here. Markdown works: **bold**,
*italics*, [links](https://example.org), lists.

Any page can show your data: {% raw %}`{{ data.profile.name }}`{% endraw %} gives {{ data.profile.name }}.
";

/// Starts the website of `store`'s data folder; returns what it made, each
/// named relative to the data folder (none when everything was there).
///
/// # Errors
///
/// When the folder is missing or locked, `vitae.toml` is not TOML (a
/// `[site]` block added to it would not help), a page cannot be read, or a
/// file cannot be written.
pub fn init(store: &Store) -> Result<Vec<String>> {
    let lock = store.lock()?;
    let mut made = Vec::new();
    let settings = read_optional(&store.path(SETTINGS_FILE))?.unwrap_or_default();
    let has_site = has_site_table(&settings).map_err(|err| Error::format(SETTINGS_FILE, err))?;
    let pages = pages::read(&store.path(&site_path(pages::DIR)))?;
    let index = pages::source_path(&format!("{}.md", pages::INDEX));
    if !pages.iter().any(|page| page.url == "/") && !store.path(&index).exists() {
        store.write_text(&lock, &index, INTRO)?;
        made.push(index);
    }
    for dir in [STATIC_DIR, TEMPLATES_DIR].map(site_path) {
        let path = store.path(&dir);
        if !path.is_dir() {
            std::fs::create_dir_all(&path).map_err(|err| Error::io(&path, err))?;
            made.push(format!("{dir}/"));
        }
    }
    if !has_site {
        let missing = || Error::Internal("the settings template has no [site]".into());
        let block = settings_block("[site]").ok_or_else(missing)?;
        let joined = format!("{}\n\n{block}\n", settings.trim_end());
        store.write_text(&lock, SETTINGS_FILE, joined.trim_start())?;
        made.push(format!("{SETTINGS_FILE} [site]"));
    }
    Ok(made)
}

/// Whether the settings text `settings` sets `site` in any form (`[site]`,
/// `[site.x]`, `site.title = …`, `site = {…}`).
///
/// # Errors
///
/// What is wrong when `settings` is not TOML.
fn has_site_table(settings: &str) -> std::result::Result<bool, toml::de::Error> {
    let table: toml::Table = toml::from_str(settings)?;
    Ok(table.contains_key("site"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::put;

    #[test]
    fn test_init_starts_a_site_and_replaces_nothing() {
        let (_dir, store) = crate::testing::with_profile("name: Ada Example\n");
        put(&store, SETTINGS_FILE, "[cv]\nrecent_years = 3\n");
        let made = init(&store).unwrap();
        assert_eq!(
            made,
            [
                "site/pages/index.md",
                "site/static/",
                "site/templates/",
                "vitae.toml [site]"
            ]
        );
        let settings = std::fs::read_to_string(store.path(SETTINGS_FILE)).unwrap();
        assert!(
            settings.starts_with("[cv]\nrecent_years = 3\n\n[site]\n"),
            "{settings}"
        );
        assert!(settings.contains("# title = "), "{settings}");
        put(&store, "site/pages/index.md", "Mine.\n");
        assert_eq!(init(&store).unwrap(), Vec::<String>::new());
        let index = std::fs::read_to_string(store.path("site/pages/index.md")).unwrap();
        assert_eq!(index, "Mine.\n");
        let again = std::fs::read_to_string(store.path(SETTINGS_FILE)).unwrap();
        assert_eq!(again, settings, "one [site] block, once");
    }

    #[test]
    fn test_init_intro_builds_into_the_home_page() {
        let (_dir, store, mut loaded) = crate::testing::loaded();
        init(&store).unwrap();
        loaded.cv.profile.interests = vec!["Tutoring".into(), "Graphs".into()];
        let out = tempfile::tempdir().unwrap();
        let options = crate::site::Options {
            pdfs: false,
            year: 2026,
        };
        crate::site::build(&store, &loaded, &options, out.path()).unwrap();
        let home = std::fs::read_to_string(out.path().join("index.html")).unwrap();
        assert!(
            home.contains("<p>Write a paragraph or two about your work here."),
            "{home}"
        );
        assert!(home.contains("</code> gives Ada Example."), "{home}");
    }

    #[test]
    fn test_has_site_table_reads_toml_not_lines() {
        let set = [
            "[site]\ntitle = \"x\"\n",
            "[site]   # note\n",
            "[ site ]\n",
            "[[site.nav]]\nlabel = \"A\"\nurl = \"/\"\n",
            "site.title = \"x\"\n",
            "site = { credit = false }\n",
        ];
        for text in set {
            assert_eq!(has_site_table(text).ok(), Some(true), "{text}");
        }
        assert_eq!(has_site_table("# [site]\n[cv]\n").ok(), Some(false));
        assert!(has_site_table("[site\n").is_err());
    }

    #[test]
    fn test_init_keeps_an_index_page_served_elsewhere() {
        let (_dir, store) = crate::testing::with_profile("name: Ada Example\n");
        let mine = "---\npermalink: /intro/\n---\nMine\n";
        put(&store, "site/pages/index.md", mine);
        let made = init(&store).unwrap();
        assert!(
            !made.iter().any(|item| item.contains("index.md")),
            "{made:?}"
        );
        assert_eq!(
            std::fs::read_to_string(store.path("site/pages/index.md")).unwrap(),
            mine
        );
    }

    #[test]
    fn test_init_keeps_a_home_page_of_yours_and_a_bad_toml_alone() {
        let (_dir, store) = crate::testing::with_profile("name: Ada Example\n");
        put(
            &store,
            "site/pages/home.html",
            "---\npermalink: /\n---\n<p>Mine</p>\n",
        );
        let made = init(&store).unwrap();
        assert!(
            !made.iter().any(|item| item.contains("index.md")),
            "{made:?}"
        );
        assert!(
            made.contains(&"vitae.toml [site]".to_owned()),
            "no vitae.toml: {made:?}"
        );
        put(&store, SETTINGS_FILE, "[cv\n");
        let err = init(&store).unwrap_err().to_string();
        assert!(err.contains("vitae.toml"), "{err}");
    }

    #[test]
    fn test_init_then_build_works_on_a_new_folder() {
        let (_dir, store) = crate::testing::folder();
        init(&store).unwrap();
        let loaded = store.load().unwrap();
        let out = tempfile::tempdir().unwrap();
        let options = crate::site::Options {
            pdfs: false,
            year: 2026,
        };
        crate::site::build(&store, &loaded, &options, out.path()).unwrap();
        let home = std::fs::read_to_string(out.path().join("index.html")).unwrap();
        assert!(home.contains("</code> gives Ada Example."), "{home}");
    }
}

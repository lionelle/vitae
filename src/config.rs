//! Where the data folder is, and the settings in its `vitae.toml`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::read_optional;
use crate::model::{Cv, Section};
use crate::problem::{Checker, Problem};
use crate::style::StyleSettings;

/// The settings file inside the data folder.
pub const SETTINGS_FILE: &str = "vitae.toml";

/// The environment variable that names the data folder.
pub const DIR_VAR: &str = "VITAE_DIR";

/// The default `vitae.toml` that `vitae init` writes. Written once and never
/// rewritten, so its comments stay.
pub const SETTINGS_TEMPLATE: &str = r#"#:schema ./.schema/vitae.json
# Settings for vitae. Every key is optional.

[cv]
# Names to bold in author and speaker lists, such as your own. None by
# default.
# self_names = ["Ada Example", "A. Example"]

# The short CV keeps work from this many recent years.
# recent_years = 5

# Section order in the long and short CVs (the résumé keeps its own).
# Sections not listed follow the listed ones in their default order; a
# user-defined section not listed goes after its `after:`, else at the end.
# order = ["education", "employment", "teaching", "publications",
#          "presentations", "advising", "grants", "service"]

# Sections to leave out of every render (the long and short CVs and the
# résumé) that does not name them with --section, by name or alias. Their
# entries stay in the data and in the
# export, so deleting the line brings a section back. Certifications print
# under education, so hiding education hides them too.
# hide = ["grants"]

# Sections the CVs leave out unless listed here, kept for a website:
# projects (projects.yml) and news (stories about your work in news.yml).
# The long CV shows them all; the short CV the current projects and the
# dated stories from the last `recent_years`. A shown section goes where
# `order` puts it, else after service, and `hide` still wins.
# show = ["projects", "news"]

# A line the long CV prints after the talks, and the website (and the
# export) after its list of them; not in a period's render.
# talks_note = "I also present to faculty committees a few times a year."

[style]
# How the CVs look: "plain" (black and white, the default) or "fancy" (a
# band across the top of the first page, the name and headline on one
# colour and the contact details on another, and a mark of colour on each
# section title).
# look = "fancy"

# The colours to start from: ink (near-black and slate, the default),
# harbor (navy and steel blue), forest (deep green and sage), plum
# (aubergine and mauve), ember (charcoal and amber) or crimson (deep red
# and grey).
# palette = "harbor"

# Any colour of your own, as six hex digits, over the palette's. The plain
# look uses accent and muted only. (These are harbor's colours.)
# [style.colors]
# name = "1B2A41"          # behind the name and headline
# name_text = "FFFFFF"     # the name and headline
# contact = "2E5E82"       # behind the contact details
# contact_text = "FFFFFF"  # the contact details
# accent = "1B2A41"        # section titles, links and award labels
# highlight = "2E5E82"     # the mark and rule on section titles
# muted = "5A6270"         # dates, numbers and the footer

[site]
# The website `vitae site build` makes in out/site/: pages for your
# sections (and your CV with its PDFs when `show` names "cv"), and the
# pages you write in site/pages/ (Markdown or HTML). site/static/ is
# copied as it is (images, a CNAME), and site/templates/ replaces any file
# of the theme. Nothing marked
# `site: false` reaches it, nor private.yml. `vitae site serve` previews
# it at http://127.0.0.1:8080/ while you edit.
# title = "Ada Example"               # the profile's name by default
# url = "https://ada.example.org"     # for canonical links
# description = "Ada Example teaches computing at Example University."
# photo = "/images/me.jpg"            # from site/static/images/
# out = "out/site"                    # where it is built, in this folder
# show = ["cv"]                       # the CV page, with its PDFs (off by default)
# service_notes = true                # service roles' notes on the site and export
# pdfs = ["long", "resume"]           # the CVs on the CV page (long by default)
# hide = ["service"]                  # built-in pages to leave out
# credit = false                      # drop "Built with vitae" from the footer
# [[site.nav]]                        # the menu (by default, the pages there are,
#                                     # less those nav_hide = ["projects"] names)
# label = "About"
# url = "/"
# [[site.social]]                     # footer links
# name = "GitHub"
# url = "https://github.com/ada"
# icon = "github"                     # or linkedin, scholar, email, university,
#                                     # or an image (/images/orcid.svg)

[openalex]
# Sent with OpenAlex requests (`vitae pubs import`). Without an API key,
# requests share a small free daily budget; a free key from
# https://openalex.org/settings/api has its own. Keep this file private if
# you set one.
# email = "you@example.com"
# api_key = "..."

# Commands to run after a change, a render, an export or a site build, in
# this folder. Each gets VITAE_EVENT, VITAE_SECTION, VITAE_ID
# (comma-separated), VITAE_DIR and VITAE_FILE (what a render or export
# wrote, or the folder a site build wrote). Their output goes to stderr; a
# failing hook is reported and the change stays. Hooks do not fire inside
# a hook. `vitae hooks run --event change` tries them.
# `timeout` is 1 to 86400 seconds. An export fires its hooks only when
# `--to` changed the file; printing the export is a preview. A render fires
# none with --contact, or with its own --form, --look, --palette, --color,
# period (--year, --from, --to) or --section (a trial).
# [[hooks]]
# on = ["change"]          # also "render", "export", "site"
# run = "vitae export --to ~/site/data/vitae.json"
# timeout = 120            # seconds
"#;

/// `~/.config/vitae/config.toml`: settings for this machine, not for a CV.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserConfig {
    /// The data folder to use when neither `--data` nor `$VITAE_DIR` is set.
    pub data_dir: Option<PathBuf>,
}

/// The data folder for this run: `--data`, then `$VITAE_DIR`, then
/// `data_dir` in `~/.config/vitae/config.toml`, then `~/.local/share/vitae`.
///
/// # Errors
///
/// Returns an error when the config file exists but cannot be read or
/// parsed, or when no home folder can be found for the default.
pub fn data_dir(flag: Option<&Path>, env: Option<&OsStr>) -> Result<PathBuf> {
    let read_config = || match dirs::config_dir() {
        Some(dir) => read_user_config(&dir.join("vitae").join("config.toml")),
        None => Ok(None),
    };
    let default = dirs::data_dir().map(|dir| dir.join("vitae"));
    resolve(flag, env, read_config, default, dirs::home_dir().as_deref())
}

/// The user config at `path`, or `None` when there is no such file.
fn read_user_config(path: &Path) -> Result<Option<UserConfig>> {
    let Some(text) = read_optional(path)? else {
        return Ok(None);
    };
    toml::from_str(&text)
        .map(Some)
        .map_err(|err| Error::format(path, err))
}

/// The table `header` (`[site]`) of [`SETTINGS_TEMPLATE`], from its header
/// to the next table's: the commented settings `vitae site init` adds to a
/// `vitae.toml` written before that table was.
#[must_use]
pub fn settings_block(header: &str) -> Option<&'static str> {
    let start = SETTINGS_TEMPLATE.find(&format!("\n{header}\n"))? + 1;
    let rest = SETTINGS_TEMPLATE.get(start..)?;
    let end = rest.get(1..)?.find("\n[").map_or(rest.len(), |at| at + 2);
    Some(rest.get(..end)?.trim_end())
}

/// The first data folder given, in priority order, with `~` expanded. The
/// user config is only read when neither `--data` nor `$VITAE_DIR` is set,
/// so a broken config cannot get in the way of an explicit folder.
fn resolve(
    flag: Option<&Path>,
    env: Option<&OsStr>,
    read_config: impl FnOnce() -> Result<Option<UserConfig>>,
    default: Option<PathBuf>,
    home: Option<&Path>,
) -> Result<PathBuf> {
    let env = env.filter(|value| !value.is_empty()).map(PathBuf::from);
    let chosen = match flag.map(Path::to_path_buf).or(env) {
        Some(path) => path,
        None => read_config()?
            .and_then(|c| c.data_dir)
            .or(default)
            .ok_or_else(|| {
                Error::Usage(format!("no data folder: pass --data or set ${DIR_VAR}"))
            })?,
    };
    Ok(expand_home(&chosen, home))
}

/// `path` with a leading `~` replaced by `home`.
fn expand_home(path: &Path, home: Option<&Path>) -> PathBuf {
    match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_path_buf(),
    }
}

/// The data folder's `vitae.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// How the CVs are built.
    #[serde(default)]
    pub cv: CvSettings,
    /// OpenAlex requests.
    #[serde(default)]
    pub openalex: OpenAlexSettings,
    /// How the CVs look.
    #[serde(default)]
    pub style: StyleSettings,
    /// The website `vitae site build` makes.
    #[serde(default)]
    pub site: crate::site::settings::SiteSettings,
    /// Commands to run after a change, a render, an export or a site build.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<Hook>,
}

/// How the CVs are built.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CvSettings {
    /// Names to bold in author and speaker lists; none by default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub self_names: Vec<String>,
    /// The short CV keeps work from this many recent years.
    #[serde(default = "default_recent_years")]
    pub recent_years: u32,
    /// Section order in the CV, by section name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Sections left out of every render that does not name them
    /// (`--section`), by name or alias; their entries stay in the data and
    /// the export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    /// Sections the CVs leave out unless named here (projects, news), by
    /// name or alias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub show: Vec<String>,
    /// A line the long CV prints after the talks (`I also present to
    /// faculty committees a few times a year.`), and the website after its
    /// list of them (not in a period's render, being about a whole career).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talks_note: Option<String>,
}

impl CvSettings {
    /// The sections every render leaves out: those `hide` names, and those left
    /// out by default ([`Section::is_opt_in`]: projects, news) unless `show` names
    /// them. Names that are no section are skipped (`check` reports them).
    #[must_use]
    pub fn left_out(&self, cv: &Cv) -> Vec<Section> {
        let shown: Vec<Section> = Section::parse_known(&self.show, cv).collect();
        let opt_in = Section::all(cv)
            .into_iter()
            .filter(|section| section.is_opt_in() && !shown.contains(section));
        Section::parse_known(&self.hide, cv).chain(opt_in).collect()
    }

    /// Records, in `check`, every name in `order`, `hide` and `show` that is
    /// no section of `cv`, and a warning for each section `show` names that
    /// is shown anyway.
    fn check(&self, cv: &Cv, check: &mut Checker<'_>) {
        let lists = [
            ("cv.order", &self.order),
            ("cv.hide", &self.hide),
            ("cv.show", &self.show),
        ];
        for (field, names) in lists {
            for name in names {
                if let Err(err) = Section::parse(name, cv) {
                    check.error("", field, err.to_string());
                }
            }
        }
        self.check_opt_in(cv, check);
    }

    /// Records a warning, in `check`, for a name in `show` that changes
    /// nothing (its section is shown anyway, or `hide` names it too), and for
    /// an opt-in section `order` places but `show` does not name.
    fn check_opt_in(&self, cv: &Cv, check: &mut Checker<'_>) {
        let opt_in: Vec<String> = Section::all(cv)
            .iter()
            .filter(|section| section.is_opt_in())
            .map(ToString::to_string)
            .collect();
        let shown: Vec<Section> = Section::parse_known(&self.show, cv).collect();
        let hidden: Vec<Section> = Section::parse_known(&self.hide, cv).collect();
        for section in &shown {
            let message = match (section.is_opt_in(), hidden.contains(section)) {
                (false, _) => format!(
                    "`{section}` is shown anyway; `show` is for {}",
                    opt_in.join(", ")
                ),
                (true, true) => format!("`{section}` is in `hide` too, which wins"),
                (true, false) => continue,
            };
            check.field_warning("", "cv.show", message);
        }
        for section in Section::parse_known(&self.order, cv) {
            if section.is_opt_in() && !shown.contains(&section) {
                let message = format!("`{section}` is left out unless `show` names it");
                check.field_warning("", "cv.order", message);
            }
        }
    }
}

impl Default for CvSettings {
    fn default() -> Self {
        Self {
            self_names: Vec::new(),
            recent_years: default_recent_years(),
            order: Vec::new(),
            hide: Vec::new(),
            show: Vec::new(),
            talks_note: None,
        }
    }
}

/// The default for `recent_years`.
fn default_recent_years() -> u32 {
    5
}

/// OpenAlex requests.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenAlexSettings {
    /// Contact email for OpenAlex's polite pool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// An OpenAlex API key, for a daily budget of your own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

/// A command to run after some events.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    /// The events that run it.
    pub on: Vec<HookEvent>,
    /// The shell command.
    pub run: String,
    /// Seconds before it is stopped.
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

/// The longest a hook may run, in seconds: a day.
pub const MAX_TIMEOUT: u64 = 86_400;

/// The default hook timeout, in seconds.
fn default_timeout() -> u64 {
    120
}

/// When a hook runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum HookEvent {
    /// After any change to the data.
    Change,
    /// After a CV is rendered.
    Render,
    /// After an export.
    Export,
    /// After `vitae site build`.
    Site,
}

impl HookEvent {
    /// The event's name, as `vitae.toml` and `VITAE_EVENT` give it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Change => "change",
            Self::Render => "render",
            Self::Export => "export",
            Self::Site => "site",
        }
    }
}

impl Settings {
    /// Records everything wrong with the settings, given the CV they
    /// describe, in `found`.
    pub fn check(&self, cv: &Cv, found: &mut Vec<Problem>) {
        let mut check = Checker::new(SETTINGS_FILE, found);
        self.cv.check(cv, &mut check);
        self.site.check(&mut check);
        for (i, hook) in self.hooks.iter().enumerate() {
            check.non_empty("", &format!("hooks[{i}].run"), &hook.run);
            if !(1..=MAX_TIMEOUT).contains(&hook.timeout) {
                let message = format!("must be 1 to {MAX_TIMEOUT} seconds");
                check.error("", &format!("hooks[{i}].timeout"), message);
            }
            if hook.on.is_empty() {
                check.error(
                    "",
                    &format!("hooks[{i}].on"),
                    "must list at least one event",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home folder for expansion tests.
    const HOME: &str = "/home/ada";

    /// `resolve` with a home of [`HOME`] and a default of `/default`.
    fn pick(flag: Option<&str>, env: Option<&str>, config: Option<&str>) -> PathBuf {
        let config = config.map(|dir| UserConfig {
            data_dir: Some(dir.into()),
        });
        let default = Some(PathBuf::from("/default"));
        resolve(
            flag.map(Path::new),
            env.map(OsStr::new),
            || Ok(config),
            default,
            Some(Path::new(HOME)),
        )
        .unwrap()
    }

    #[test]
    fn test_resolve_priority_order() {
        assert_eq!(
            pick(Some("/flag"), Some("/env"), Some("/cfg")),
            PathBuf::from("/flag")
        );
        assert_eq!(
            pick(None, Some("/env"), Some("/cfg")),
            PathBuf::from("/env")
        );
        assert_eq!(pick(None, None, Some("/cfg")), PathBuf::from("/cfg"));
        assert_eq!(pick(None, None, None), PathBuf::from("/default"));
    }

    #[test]
    fn test_resolve_ignores_empty_env_and_expands_home() {
        assert_eq!(pick(None, Some(""), None), PathBuf::from("/default"));
        assert_eq!(
            pick(None, None, Some("~/cv")),
            PathBuf::from("/home/ada/cv")
        );
        assert_eq!(pick(Some("~"), None, None), PathBuf::from(HOME));
        assert_eq!(pick(Some("a/~b"), None, None), PathBuf::from("a/~b"));
    }

    #[test]
    fn test_resolve_without_any_source_is_an_error() {
        let err = resolve(None, None, || Ok(None), None, None).unwrap_err();
        assert!(err.to_string().contains("--data"));
    }

    #[test]
    fn test_resolve_skips_user_config_when_flag_or_env_given() {
        let broken = || Err(Error::Usage("read".into()));
        let home = Some(Path::new(HOME));
        let flag = resolve(Some(Path::new("/flag")), None, broken, None, home).unwrap();
        assert_eq!(flag, PathBuf::from("/flag"));
        let env = resolve(None, Some(OsStr::new("/env")), broken, None, home).unwrap();
        assert_eq!(env, PathBuf::from("/env"));
        assert!(resolve(None, None, broken, None, home).is_err());
    }

    #[test]
    fn test_read_user_config_missing_present_and_bad() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        assert_eq!(read_user_config(&path).unwrap(), None);
        std::fs::write(&path, "data_dir = \"/cv\"\n").unwrap();
        assert_eq!(
            read_user_config(&path).unwrap().unwrap().data_dir,
            Some("/cv".into())
        );
        std::fs::write(&path, "data_dri = 1\n").unwrap();
        assert!(
            read_user_config(&path)
                .unwrap_err()
                .to_string()
                .contains("config.toml")
        );
    }

    #[test]
    fn test_settings_template_parses_to_defaults() {
        let settings: Settings = toml::from_str(SETTINGS_TEMPLATE).unwrap();
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.cv.recent_years, 5);
    }

    /// The template from the table `from` to the table `to`, its example
    /// keys uncommented (lines like `# key = …`, `# [table]`).
    fn uncommented(from: &str, to: &str) -> String {
        let start = SETTINGS_TEMPLATE.find(from).unwrap();
        let end = SETTINGS_TEMPLATE.find(to).unwrap();
        SETTINGS_TEMPLATE[start..end]
            .lines()
            .map(|line| match line.strip_prefix("# ") {
                Some(key) if key.contains(" = ") || key.starts_with('[') => key,
                _ => line,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn test_settings_template_style_example_is_fancy_harbor() {
        let settings: Settings = toml::from_str(&uncommented("[style]", "[site]")).unwrap();
        let style = settings.style.resolve();
        assert_eq!(style.look, crate::style::Look::Fancy);
        assert_eq!(style.colors, crate::style::Palette::Harbor.colors());
    }

    #[test]
    fn test_settings_block_is_one_table_or_none() {
        let site = settings_block("[site]").unwrap();
        assert!(
            site.starts_with("[site]\n#") && site.ends_with("(/images/orcid.svg)"),
            "{site}"
        );
        assert!(!site.contains("[openalex]"));
        assert_eq!(settings_block("[nothing]"), None);
    }

    #[test]
    fn test_settings_template_site_example_parses_and_checks_clean() {
        let settings: Settings = toml::from_str(&uncommented("[site]", "[openalex]")).unwrap();
        let site = &settings.site;
        assert_eq!(site.title.as_deref(), Some("Ada Example"));
        assert_eq!(
            (site.nav.len(), site.social.len(), site.credit),
            (1, 1, false)
        );
        assert_eq!(site.hide, ["service"]);
        let mut found = Vec::new();
        settings.check(&Cv::default(), &mut found);
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn test_settings_hooks_parse_with_default_timeout() {
        let text = "[[hooks]]\non = [\"change\", \"export\"]\nrun = \"echo hi\"\n";
        let settings: Settings = toml::from_str(text).unwrap();
        assert_eq!(settings.hooks[0].on, [HookEvent::Change, HookEvent::Export]);
        assert_eq!(settings.hooks[0].timeout, 120);
        assert!(toml::from_str::<Settings>("[cv]\nrecent = 3\n").is_err());
    }

    #[test]
    fn test_hook_event_name_matches_serde() {
        for event in [
            HookEvent::Change,
            HookEvent::Render,
            HookEvent::Export,
            HookEvent::Site,
        ] {
            assert_eq!(serde_json::to_value(event).unwrap(), event.name());
        }
    }

    #[test]
    fn test_settings_check_hook_timeout_bounds() {
        let problems = |timeout: u64| {
            let text = format!("[[hooks]]\non = [\"change\"]\nrun = \"x\"\ntimeout = {timeout}\n");
            let settings: Settings = toml::from_str(&text).unwrap();
            let mut found = Vec::new();
            settings.check(&Cv::default(), &mut found);
            found.iter().map(ToString::to_string).collect::<Vec<_>>()
        };
        assert_eq!(problems(1), Vec::<String>::new());
        assert_eq!(problems(MAX_TIMEOUT), Vec::<String>::new());
        for bad in [0, MAX_TIMEOUT + 1] {
            let found = problems(bad);
            assert!(
                found[0].contains("hooks[0].timeout: must be 1 to 86400 seconds"),
                "{found:?}"
            );
        }
    }

    #[test]
    fn test_settings_check_order_hide_and_hooks() {
        let text = "[cv]\norder = [\"teaching\", \"hobbies\"]\nhide = [\"talks\", \"grant\", \"pets\"]\nshow = [\"press\", \"grants\", \"gossip\"]\n[[hooks]]\non = []\nrun = \"\"\n";
        let settings: Settings = toml::from_str(text).unwrap();
        let mut found = Vec::new();
        settings.check(&Cv::default(), &mut found);
        let text: Vec<String> = found.iter().map(ToString::to_string).collect();
        let all: Vec<String> = Section::all(&Cv::default())
            .iter()
            .map(ToString::to_string)
            .collect();
        let none = |field: &str, name: &str| {
            format!(
                "vitae.toml cv.{field}: no section `{name}`; sections are: {}",
                all.join(", ")
            )
        };
        assert_eq!(
            text,
            [
                none("order", "hobbies"),
                none("hide", "pets"),
                none("show", "gossip"),
                "warning: vitae.toml cv.show: `grants` is shown anyway; `show` is for projects, news".into(),
                "vitae.toml hooks[0].run: must not be empty".into(),
                "vitae.toml hooks[0].on: must list at least one event".into(),
            ]
        );
    }

    #[test]
    fn test_settings_check_warns_when_show_or_order_do_nothing() {
        let text =
            "[cv]\norder = [\"stories\", \"teaching\"]\nhide = [\"news\"]\nshow = [\"press\"]\n";
        let settings: Settings = toml::from_str(text).unwrap();
        let mut found = Vec::new();
        settings.check(&Cv::default(), &mut found);
        let text: Vec<String> = found.iter().map(ToString::to_string).collect();
        assert_eq!(
            text,
            ["warning: vitae.toml cv.show: `news` is in `hide` too, which wins"]
        );
        let unshown: Settings = toml::from_str("[cv]\norder = [\"news\"]\n").unwrap();
        found.clear();
        unshown.check(&Cv::default(), &mut found);
        assert_eq!(
            found[0].to_string(),
            "warning: vitae.toml cv.order: `news` is left out unless `show` names it"
        );
    }

    #[test]
    fn test_cv_settings_left_out_by_hide() {
        let mut cv = Cv::default();
        let skills = crate::testing::custom_section("skills", "title: Skills\nlayout: list\n");
        cv.custom.push(skills);
        let settings = CvSettings {
            hide: vec![
                "Talks".into(),
                "grant".into(),
                "SKILLS".into(),
                "pets".into(),
            ],
            ..CvSettings::default()
        };
        assert_eq!(
            settings.left_out(&cv),
            [
                Section::Presentations,
                Section::Grants,
                Section::Custom("skills".into()),
                Section::Projects,
                Section::News
            ]
        );
    }

    #[test]
    fn test_cv_settings_left_out_news_and_projects_unless_shown() {
        let cv = Cv::default();
        let opt_in = [Section::Projects, Section::News];
        assert_eq!(CvSettings::default().left_out(&cv), opt_in);
        let shown = CvSettings {
            show: vec!["press".into(), "grants".into(), "pets".into()],
            ..CvSettings::default()
        };
        assert_eq!(shown.left_out(&cv), [Section::Projects]);
        let all = CvSettings {
            show: vec!["software".into(), "news".into()],
            ..CvSettings::default()
        };
        assert_eq!(all.left_out(&cv), Vec::<Section>::new());
        let both = CvSettings {
            hide: vec!["news".into()],
            ..shown
        };
        assert_eq!(both.left_out(&cv), [Section::News, Section::Projects]);
    }
}

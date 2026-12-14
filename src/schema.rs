//! JSON Schemas for the data files.
//!
//! `vitae` rewrites YAML without its comments, so field documentation lives
//! in schemas instead: each written file points its editor at
//! `.schema/<name>.json` through a `yaml-language-server` line, which gives
//! completion, hover docs and validation while editing by hand.

use schemars::generate::SchemaSettings;
use schemars::{Schema, schema_for};

use crate::config::Settings;
use crate::error::{Error, Result};
use crate::model::{
    Advising, Course, CustomSection, Grants, Position, Presentations, Private, Profile, Project,
    ServiceGroup, Story,
};

/// The folder, inside the data folder, that holds the schemas.
pub const DIR: &str = ".schema";

/// The schemas of the data folder's files, by name. File `x.yml` uses
/// schema `x`; user-defined sections use `section`, and `vitae.toml` uses
/// `vitae`.
pub const NAMES: [&str; 12] = [
    "profile",
    "employment",
    "teaching",
    "presentations",
    "service",
    "advising",
    "grants",
    "news",
    "projects",
    "private",
    "section",
    "vitae",
];

/// The schema of `vitae export`'s JSON, for a website to check against. It
/// is not one of [`NAMES`], which describe the data folder's files, and it
/// describes output: a field left out when empty is not required.
pub const EXPORT: &str = "export";

/// The schema called `name`, as pretty-printed JSON.
///
/// # Errors
///
/// [`Error::Usage`] listing the names when there is no such schema, and
/// [`Error::Internal`] if it cannot be serialised (which never happens).
pub fn json(name: &str) -> Result<String> {
    let schema = schema(name).ok_or_else(|| {
        Error::Usage(format!(
            "no schema `{name}`; schemas are: {}, {EXPORT}",
            NAMES.join(", ")
        ))
    })?;
    crate::fsutil::json_text(&schema, &format!("schema `{name}` as JSON"))
}

/// The schema called `name`.
fn schema(name: &str) -> Option<Schema> {
    Some(match name {
        "profile" => schema_for!(Profile),
        "employment" => schema_for!(Vec<Position>),
        "teaching" => schema_for!(Vec<Course>),
        "presentations" => schema_for!(Presentations),
        "service" => schema_for!(Vec<ServiceGroup>),
        "advising" => schema_for!(Advising),
        "grants" => schema_for!(Grants),
        "news" => schema_for!(Vec<Story>),
        "projects" => schema_for!(Vec<Project>),
        "private" => schema_for!(Private),
        "section" => schema_for!(CustomSection),
        "vitae" => schema_for!(Settings),
        EXPORT => SchemaSettings::default()
            .for_serialize()
            .into_generator()
            .into_root_schema_for::<crate::export::Export>(),
        _ => return None,
    })
}

/// The schema for data file `file` (relative to the data folder): `section`
/// for user-defined sections, else the file's stem (`employment.yml` →
/// `employment`).
#[must_use]
pub fn for_file(file: &str) -> &str {
    if std::path::Path::new(file).starts_with(crate::model::custom::DIR) {
        return "section";
    }
    file.strip_suffix(".yml").unwrap_or(file)
}

/// The path of schema `name`, relative to the data folder.
#[must_use]
pub fn path(name: &str) -> String {
    format!("{DIR}/{name}.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_schema_is_valid_json_with_properties() {
        for name in NAMES {
            let value: serde_json::Value = serde_json::from_str(&json(name).unwrap()).unwrap();
            let text = value.to_string();
            assert!(text.contains("\"properties\""), "{name} has no properties");
        }
    }

    #[test]
    fn test_schema_carries_field_docs_and_rejects_unknown_fields() {
        let value: serde_json::Value = serde_json::from_str(&json("employment").unwrap()).unwrap();
        let text = value.to_string();
        assert!(text.contains("When it ended; leave out while current."));
        assert!(text.contains("\"additionalProperties\":false"));
    }

    #[test]
    fn test_unknown_schema_lists_names() {
        let err = json("hobbies").unwrap_err().to_string();
        assert!(err.contains("schemas are: profile, employment"), "{err}");
    }

    #[test]
    fn test_for_file_matches_every_yaml_file() {
        assert_eq!(for_file("sections/skills.yml"), "section");
        assert_eq!(for_file("employment.yml"), "employment");
        assert_eq!(for_file("private.yml"), "private");
        for file in [
            "profile.yml",
            "teaching.yml",
            "presentations.yml",
            "service.yml",
            "advising.yml",
            "grants.yml",
            "news.yml",
            "projects.yml",
        ] {
            assert!(NAMES.contains(&for_file(file)), "{file}");
        }
    }

    #[test]
    fn test_path() {
        assert_eq!(path("profile"), ".schema/profile.json");
    }
}

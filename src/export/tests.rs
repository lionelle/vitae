use super::*;
use crate::store::Store;

/// The academic sample, loaded.
fn sample() -> crate::store::Loaded {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/samples/academic");
    Store::new(dir).load().unwrap()
}

/// `text` read as YAML.
fn yaml<T: serde::de::DeserializeOwned>(text: &str) -> T {
    serde_norway::from_str(text).unwrap()
}

/// A CV with something to leave out in every kind of section.
fn hidden() -> Cv {
    let mut cv = Cv {
        teaching: yaml(
            "- {id: a, title: Shown, school: U}\n- {id: b, title: Hidden, school: U, site: false}\n",
        ),
        service: yaml(
            "- group: U\n  roles:\n  - {id: r, name: Board, level: U, start: 2020, notes: [private]}\n\
             - group: Gone\n  roles:\n  - {id: g, name: Club, level: C, start: 2020, site: false}\n",
        ),
        ..Cv::default()
    };
    let parsed = crate::model::bib::parse(
        "@misc{old, title={Old}, author={A B}, year={2019}}\n\
         @misc{new, title={New}, author={A B}, year={2024}}\n\
         @misc{todo, title={To Review}, author={A B}, year={2025}, cvreview={true}}\n",
    );
    cv.publications = parsed.publications;
    let section = |name: &str, site: bool| CustomSection {
        name: name.into(),
        site,
        ..yaml("title: T\nlayout: list\n")
    };
    cv.custom = vec![section("shown", true), section("hidden", false)];
    cv
}

#[test]
fn test_export_leaves_out_what_stays_off_the_website() {
    let export = export(&hidden(), &Settings::default());
    let titles: Vec<&str> = export.teaching.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Shown"]);
    assert_eq!(export.service.len(), 1);
    assert_eq!(export.service[0].roles[0].notes, Vec::<String>::new());
    let keys: Vec<&str> = export
        .publications
        .iter()
        .map(|p| p.entry.key.as_str())
        .collect();
    assert_eq!(keys, ["new", "old"]);
    let names: Vec<&str> = export.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["shown"]);
}

#[test]
fn test_export_carries_version_and_formatted_citations() {
    let loaded = sample();
    let export = export(&loaded.cv, &loaded.settings);
    assert_eq!(export.schema_version, SCHEMA_VERSION);
    assert!(export.generator.starts_with("vitae "));
    let first = &export.publications[0];
    assert_eq!(first.citation_text, first.citation.to_plain());
    assert!(
        first.citation_text.contains(&first.entry.title),
        "{}",
        first.citation_text
    );
    let talk = &export.presentations.talks[0];
    assert!(
        talk.citation_text
            .starts_with(&format!("{}:", talk.entry.kind))
    );
}

#[test]
fn test_to_json_flattens_entries_and_names_sections() {
    let loaded = sample();
    let json: serde_json::Value =
        serde_json::from_str(&to_json(&export(&loaded.cv, &loaded.settings)).unwrap()).unwrap();
    assert_eq!(json["schema_version"], 1);
    let paper = &json["publications"][0];
    assert!(
        paper["key"].is_string() && paper["citation"].is_array(),
        "{paper}"
    );
    assert!(json["sections"][0]["name"].is_string());
    assert!(json["sections"][0]["entries"].is_array());
    assert!(json["employment"][0].get("site_role").is_some());
}

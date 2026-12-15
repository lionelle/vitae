//! Tests for the public JSON snapshot: what stays off the website, its version,
//! citations, and its schema.

use super::*;
use crate::store::Store;

/// The academic sample, loaded.
fn sample() -> crate::store::Loaded {
    crate::testing::academic().load().unwrap()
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
    let section = |name: &str, site: bool| {
        crate::testing::custom_section(name, &format!("title: T\nlayout: list\nsite: {site}\n"))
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
fn test_public_leaves_out_what_stays_off_the_website() {
    let cv = hidden();
    let settings = Settings::default();
    let public = public(&cv, &settings);
    let titles: Vec<&str> = public.teaching.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Shown"]);
    assert_eq!(public.service.len(), 1);
    assert!(public.service[0].roles.iter().all(|r| r.notes.is_empty()));
    assert!(public.publications.iter().all(|p| !p.review));
    let sections: Vec<&str> = public.custom.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(sections, ["shown"]);
    assert_eq!(
        super::public(&public, &settings),
        public,
        "nothing more to leave out"
    );
}

#[test]
fn test_public_keeps_service_notes_when_the_site_publishes_them() {
    let cv = hidden();
    let mut settings = Settings::default();
    settings.site.service_notes = true;
    let public = public(&cv, &settings);
    assert_eq!(public.service[0].roles[0].notes, ["private"]);
    let export = export(&cv, &settings);
    assert_eq!(export.service[0].roles[0].notes, ["private"]);
}

#[test]
fn test_export_keeps_what_cv_hide_leaves_out_of_renders() {
    let cv = hidden();
    let mut settings = Settings::default();
    settings.cv.hide = ["teaching", "service", "publications", "shown"]
        .map(str::to_owned)
        .to_vec();
    let json = |settings: &Settings| to_json(&export(&cv, settings)).unwrap();
    assert_eq!(json(&settings), json(&Settings::default()));
    let export = export(&cv, &settings);
    assert!(!export.teaching.is_empty() && !export.publications.is_empty());
    assert_eq!(export.sections.len(), 1);
}

#[test]
fn test_export_carries_news_shown_or_not() {
    let loaded = sample();
    assert_eq!(loaded.settings.cv.show, ["projects", "news"]);
    let news = export(&loaded.cv, &loaded.settings).news;
    assert_eq!(news.len(), 3);
    assert_eq!(news[1].tag.as_deref(), Some("my student"));
    assert_eq!(news, export(&loaded.cv, &Settings::default()).news);
}

#[test]
fn test_export_carries_projects_on_the_site_shown_or_not() {
    let loaded = sample();
    assert_eq!(loaded.cv.projects.len(), 3);
    let projects = export(&loaded.cv, &loaded.settings).projects;
    let ids: Vec<&str> = projects.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["gradeflow-2019", "pathways-mentoring-program-2021"]);
    assert!(projects[0].highlight && projects[0].links.len() == 1);
    assert_eq!(projects, export(&loaded.cv, &Settings::default()).projects);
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
fn test_export_bolds_only_self_names() {
    let mut loaded = sample();
    let bold = |settings: &Settings| -> Vec<String> {
        let export = export(&loaded.cv, settings);
        let spans = export.publications.iter().flat_map(|p| &p.citation.0);
        let strong = spans.filter(|s| s.style == crate::rich::Style::Strong);
        strong.map(|s| s.text.clone()).collect()
    };
    assert_eq!(bold(&loaded.settings), Vec::<String>::new());
    let name = loaded.cv.profile.name.clone();
    loaded.settings.cv.self_names = vec![name.clone()];
    assert!(bold(&loaded.settings).contains(&name), "{name}");
}

#[test]
fn test_to_json_flattens_entries_and_names_sections() {
    let loaded = sample();
    let json: serde_json::Value =
        serde_json::from_str(&to_json(&export(&loaded.cv, &loaded.settings)).unwrap()).unwrap();
    assert_eq!(json["schema_version"], 2);
    let paper = &json["publications"][0];
    assert!(
        paper["key"].is_string() && paper["citation"].is_array(),
        "{paper}"
    );
    assert!(json["sections"][0]["name"].is_string());
    assert!(json["sections"][0]["entries"].is_array());
    assert!(json["employment"][0].get("site_role").is_some());
    let talks = &json["presentations"];
    assert_eq!(
        talks["note"],
        "I also give two or three departmental talks a year on teaching practice."
    );
    let keynote = &talks["talks"][0];
    assert_eq!(
        (&keynote["key"], &keynote["type"], &keynote["speakers"]),
        (
            &serde_json::json!("okafor2025keynote"),
            &serde_json::json!("Keynote"),
            &serde_json::json!(["Maya Okafor"])
        )
    );
    let papers = json["publications"].as_array().unwrap();
    assert!(papers.iter().all(|p| p.get("event").is_none()));
}

#[test]
fn test_public_and_export_leave_out_talks_to_review() {
    let mut loaded = sample();
    let count = loaded.cv.talks.len();
    loaded.cv.talks[0].review = true;
    assert_eq!(public(&loaded.cv, &loaded.settings).talks.len(), count - 1);
    let export = export(&loaded.cv, &loaded.settings);
    assert_eq!(export.presentations.talks.len(), count - 1);
}

/// Checks `value` against `schema` (resolving `$ref` in `root`) for what
/// the export schema uses: types, required keys, properties, items and
/// `anyOf`. Returns the path of the first mismatch.
fn mismatch(
    value: &serde_json::Value,
    schema: &serde_json::Value,
    root: &serde_json::Value,
    at: &str,
) -> Option<String> {
    if let Some(name) = schema.get("$ref").and_then(|r| r.as_str()) {
        let def = &root["$defs"][name.trim_start_matches("#/$defs/")];
        return mismatch(value, def, root, at);
    }
    if let Some(any) = schema.get("anyOf").and_then(|a| a.as_array()) {
        let fits = any.iter().any(|s| mismatch(value, s, root, at).is_none());
        return (!fits).then(|| format!("{at}: fits no anyOf"));
    }
    if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
        let missing = required
            .iter()
            .filter_map(|k| k.as_str())
            .find(|k| value.get(k).is_none());
        if let Some(key) = missing {
            return Some(format!("{at}.{key} is required but missing"));
        }
    }
    children(value, schema, root, at)
}

/// [`mismatch`] for the properties and items of `value`.
fn children(
    value: &serde_json::Value,
    schema: &serde_json::Value,
    root: &serde_json::Value,
    at: &str,
) -> Option<String> {
    if let (Some(object), Some(properties)) = (value.as_object(), schema.get("properties")) {
        let checked = object
            .iter()
            .filter_map(|(k, v)| Some((k, v, properties.get(k)?)));
        for (key, child, property) in checked {
            if let Some(found) = mismatch(child, property, root, &format!("{at}.{key}")) {
                return Some(found);
            }
        }
    }
    let (items, schema_items) = (value.as_array()?, schema.get("items")?);
    items
        .iter()
        .enumerate()
        .find_map(|(i, item)| mismatch(item, schema_items, root, &format!("{at}[{i}]")))
}

#[test]
fn test_export_schema_accepts_the_sample_export() {
    let loaded = sample();
    let json: serde_json::Value =
        serde_json::from_str(&to_json(&export(&loaded.cv, &loaded.settings)).unwrap()).unwrap();
    let schema: serde_json::Value =
        serde_json::from_str(&crate::schema::json(crate::schema::EXPORT).unwrap()).unwrap();
    assert_eq!(mismatch(&json, &schema, &schema, "export"), None);
    let broken = serde_json::json!({"schema_version": 1});
    assert!(mismatch(&broken, &schema, &schema, "export").is_some());
}

#[test]
fn test_snapshot_needs_a_valid_folder_but_not_private_yml() {
    let empty = tempfile::tempdir().unwrap();
    assert!(snapshot(&Store::new(empty.path())).is_err());
    let (dir, store) = crate::testing::folder();
    std::fs::write(store.path("private.yml"), "phone: [unclosed\n").unwrap();
    let json = snapshot(&store).unwrap();
    assert!(json.contains("Ada Example"), "{json}");
    let file = dir.path().join("out/site.json");
    assert!(write_to(&store, &file).unwrap());
    assert!(!write_to(&store, &file).unwrap());
}

#[test]
fn test_is_export_knows_any_version_and_nothing_else() {
    let text = to_json(&export(&Cv::default(), &Settings::default())).unwrap();
    assert!(is_export(&text));
    assert!(is_export(r#"{"generator": "vitae 0.0.1"}"#));
    for other in ["", "{}", r#"{"generator": "other 1.0"}"#, "vitae"] {
        assert!(!is_export(other), "{other}");
    }
}

use serde_json::json;

use super::*;
use crate::edit::fields::object;
use crate::fetch::recorded::Recorded;

/// A folder imported from the made-up website fixture, with the recorded
/// example author as its OpenAlex id and a hook that logs each change.
fn folder() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/website");
    crate::init::init(&store, Some(std::path::Path::new(fixture)), None).unwrap();
    let profile = std::fs::read_to_string(store.path("profile.yml")).unwrap();
    let profile = profile.replace("openalex: A0000000001", "openalex: A5000000001");
    std::fs::write(store.path("profile.yml"), profile).unwrap();
    let hook =
        "[[hooks]]\non = [\"change\", \"export\"]\nrun = \"echo \\\"$VITAE_EVENT $VITAE_ID\\\"\"\n";
    std::fs::write(store.path("vitae.toml"), hook).unwrap();
    (dir, store)
}

/// Runs `tool` on `store` with `http`, hooks on.
fn call(
    store: &Store,
    http: &Recorded,
    tool: impl FnOnce(&Ctx<'_>) -> Result<Value>,
) -> Result<Value> {
    tool(&Ctx {
        store,
        http,
        hooks: true,
    })
}

#[test]
fn test_check_and_list_sections() {
    let (_dir, store) = folder();
    let http = Recorded::default();
    let report = call(&store, &http, check).unwrap();
    assert_eq!(report["ok"], true);
    let sections = call(&store, &http, list_sections).unwrap();
    let sections = sections.as_array().unwrap();
    assert!(sections.iter().any(|s| s["section"] == "presentations"));
}

#[test]
fn test_describe_section_gives_fields_or_bibtex_names() {
    let (_dir, store) = folder();
    let http = Recorded::default();
    let talk = SectionRequest {
        section: "talk".into(),
    };
    let schema = call(&store, &http, |ctx| describe_section(ctx, &talk)).unwrap();
    assert!(schema["properties"]["title"].is_object(), "{schema}");
    let papers = SectionRequest {
        section: "papers".into(),
    };
    let fields = call(&store, &http, |ctx| describe_section(ctx, &papers)).unwrap();
    assert!(fields["fields"].as_str().unwrap().contains("BibTeX"));
}

#[test]
fn test_query_then_get_entry() {
    let (_dir, store) = folder();
    let http = Recorded::default();
    let request = QueryRequest {
        section: "talks".into(),
        since: None,
        text: None,
    };
    let talks = call(&store, &http, |ctx| query(ctx, &request)).unwrap();
    let id = talks[0]["id"].as_str().unwrap().to_owned();
    let entry = EntryRequest {
        section: "talks".into(),
        id,
    };
    let found = call(&store, &http, |ctx| get_entry(ctx, &entry)).unwrap();
    assert_eq!(found["section"], "presentations");
}

#[test]
fn test_get_entry_and_query_report_unknowns() {
    let (_dir, store) = folder();
    let http = Recorded::default();
    let missing = EntryRequest {
        section: "talks".into(),
        id: "nope".into(),
    };
    let err = call(&store, &http, |ctx| get_entry(ctx, &missing)).unwrap_err();
    assert_eq!(err.to_string(), "no entry with id `nope` in presentations");
    let unknown = QueryRequest {
        section: "hobbies".into(),
        since: None,
        text: None,
    };
    assert!(call(&store, &http, |ctx| query(ctx, &unknown)).is_err());
}

/// Adds a talk titled `title` through the tool.
fn add_talk(store: &Store, title: &str) -> Value {
    let fields =
        object(json!({"type": "Panel", "title": title, "event": "Summit", "date": "2026-02"}));
    let request = AddRequest {
        section: "talk".into(),
        fields,
    };
    call(store, &Recorded::default(), |ctx| add_entry(ctx, request)).unwrap()
}

#[test]
fn test_add_entry_returns_the_change_and_its_hooks() {
    let (_dir, store) = folder();
    let added = add_talk(&store, "Via MCP");
    assert_eq!(added["changed"]["ids"], json!(["via-mcp-2026"]));
    assert_eq!(added["hooks"][0]["stdout"], "change via-mcp-2026\n");
}

#[test]
fn test_update_entry_sets_fields_and_needs_a_change() {
    let (_dir, store) = folder();
    add_talk(&store, "Via MCP");
    let http = Recorded::default();
    let update = |set: Fields| UpdateRequest {
        section: "talks".into(),
        id: "via-mcp-2026".into(),
        set,
        push: Fields::new(),
    };
    let when = update(object(json!({"when": "February 2, 2026"})));
    call(&store, &http, |ctx| update_entry(ctx, when)).unwrap();
    assert!(
        call(&store, &http, |ctx| update_entry(
            ctx,
            update(Fields::new())
        ))
        .is_err()
    );
    let talks = store.load().unwrap().cv.presentations.talks;
    let talk = talks.iter().find(|t| t.id == "via-mcp-2026").unwrap();
    assert_eq!(talk.when.as_deref(), Some("February 2, 2026"));
}

#[test]
fn test_end_entry_and_create_section() {
    let (_dir, store) = folder();
    let http = Recorded::default();
    let role = crate::model::service::roles(&store.load().unwrap().cv.service)
        .next()
        .unwrap()
        .id
        .clone();
    let end = EndRequest {
        section: "service".into(),
        id: role.clone(),
        date: Some("2030".into()),
    };
    call(&store, &http, |ctx| end_entry(ctx, &end)).unwrap();
    let bad = EndRequest {
        section: "service".into(),
        id: role,
        date: Some("someday".into()),
    };
    assert!(call(&store, &http, |ctx| end_entry(ctx, &bad)).is_err());
    let new = SectionNewRequest {
        name: "skills".into(),
        title: "Skills".into(),
        layout: Layout::Categories,
        forms: vec![],
        after: None,
    };
    let created = call(&store, &http, |ctx| create_section(ctx, new)).unwrap();
    assert_eq!(created["changed"]["files"], json!(["sections/skills.yml"]));
}

#[test]
fn test_hooks_stay_quiet_when_off() {
    let (_dir, store) = folder();
    let ctx = Ctx {
        store: &store,
        http: &Recorded::default(),
        hooks: false,
    };
    let fields = object(json!({"type": "Panel", "title": "Quiet", "event": "E", "date": 2026}));
    let added = add_entry(
        &ctx,
        AddRequest {
            section: "talk".into(),
            fields,
        },
    )
    .unwrap();
    assert_eq!(added["hooks"], json!([]));
}

#[test]
fn test_paper_tools_add_by_doi_and_import_from_openalex() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let doi = DoiRequest {
        doi: "10.5555/2024.1001".into(),
        fields: object(json!({"venueshort": "ECCE 2024"})),
    };
    let added = call(&store, &http, |ctx| add_paper_from_doi(ctx, doi)).unwrap();
    assert_eq!(added["changed"]["ids"], json!(["example2024testing"]));
    let dry = ImportRequest {
        dry_run: true,
        ..ImportRequest::default()
    };
    let listed = call(&store, &http, |ctx| pubs_import(ctx, &dry)).unwrap();
    let ids: Vec<&str> = listed["new"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["openalex"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["W4000000003", "W4000000004", "W4000000005", "W4000000006"]
    );
    let one = ImportRequest {
        works: Some(vec!["W4000000004".into()]),
        ..ImportRequest::default()
    };
    let imported = call(&store, &http, |ctx| pubs_import(ctx, &one)).unwrap();
    assert_eq!(imported["changed"]["ids"], json!(["example2021workshop"]));
}

#[test]
fn test_export_returns_or_writes_and_render_writes_tex() {
    let (dir, store) = folder();
    let http = Recorded::default();
    let snapshot = call(&store, &http, |ctx| export(ctx, &ExportRequest::default())).unwrap();
    assert_eq!(snapshot["schema_version"], 1);
    let to = ExportRequest {
        to: Some(dir.path().join("site.json")),
    };
    let written = call(&store, &http, |ctx| export(ctx, &to)).unwrap();
    assert_eq!(
        (
            written["changed"].as_bool(),
            written["hooks"][0]["stdout"].as_str()
        ),
        (Some(true), Some("export \n"))
    );
    let again = call(&store, &http, |ctx| export(ctx, &to)).unwrap();
    assert_eq!(
        (again["changed"].as_bool(), again["hooks"].clone()),
        (Some(false), json!([]))
    );
    let tex = RenderRequest {
        template: "short".into(),
        contact: false,
        tex_only: true,
    };
    let rendered = call(&store, &http, |ctx| render(ctx, &tex)).unwrap();
    assert!(
        rendered["file"].as_str().unwrap().ends_with("-short.tex"),
        "{rendered}"
    );
}

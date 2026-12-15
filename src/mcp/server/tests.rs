//! Tests for the rmcp wrappers: every tool answers with a JSON object or a
//! tool error.

use serde_json::json;

use super::*;
use crate::edit::fields::{Fields, object};
use crate::model::custom::Layout;
use crate::render::Format;
use crate::style::StyleOverride;

/// A server on a new folder for Ada Example, hooks off.
fn server() -> (tempfile::TempDir, Server) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path());
    crate::init::init(&store, None, Some("Ada Example")).unwrap();
    (dir, Server::new(store, false))
}

/// Runs `future` to its end.
fn block<F: std::future::Future>(future: F) -> F::Output {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    runtime.unwrap().block_on(future)
}

/// The JSON object a successful call returned (MCP's structured content
/// must be an object).
fn ok(result: &CallToolResult) -> Value {
    assert_ne!(result.is_error, Some(true), "{result:?}");
    let value = result.structured_content.clone().unwrap();
    assert!(value.is_object(), "{value}");
    value
}

/// The message of a failed call.
fn failed(result: &CallToolResult) -> String {
    assert_eq!(result.is_error, Some(true), "{result:?}");
    serde_json::to_string(&result.content).unwrap()
}

#[test]
fn test_reply_wraps_values_and_errors() {
    assert_eq!(ok(&reply(Ok(json!({"a": 1}))))["a"], 1);
    assert!(failed(&reply(Err(Error::Usage("nope".into())))).contains("nope"));
}

#[test]
fn test_check_and_list_sections_return_objects() {
    let (_dir, server) = server();
    assert_eq!(ok(&block(server.check()))["ok"], true);
    assert!(ok(&block(server.list_sections()))["sections"].is_array());
}

#[test]
fn test_describe_section_query_and_get_entry_return_objects() {
    let (_dir, server) = server();
    let talk = SectionRequest {
        section: "talk".into(),
    };
    assert!(ok(&block(server.describe_section(Parameters(talk))))["properties"].is_object());
    let talks = QueryRequest {
        section: "talks".into(),
        since: None,
        text: None,
    };
    assert_eq!(
        ok(&block(server.query(Parameters(talks))))["entries"],
        json!([])
    );
    let missing = EntryRequest {
        section: "talks".into(),
        id: "x".into(),
    };
    assert!(failed(&block(server.get_entry(Parameters(missing)))).contains("no entry with id `x`"));
}

#[test]
fn test_add_update_and_end_entry_change_the_folder() {
    let (_dir, server) = server();
    let fields = object(json!({"title": "Dev", "org": "Acme", "start": 2020}));
    let added = block(server.add_entry(Parameters(AddRequest {
        section: "job".into(),
        fields,
    })));
    assert_eq!(ok(&added)["changed"]["ids"], json!(["dev-2020"]));
    let set = object(json!({"location": "Remote"}));
    let update = UpdateRequest {
        section: "jobs".into(),
        id: "dev-2020".into(),
        set,
        push: Fields::new(),
    };
    ok(&block(server.update_entry(Parameters(update))));
    let end = EndRequest {
        section: "jobs".into(),
        id: "dev-2020".into(),
        date: Some("2024".into()),
    };
    ok(&block(server.end_entry(Parameters(end))));
    let job = &server.store.load().unwrap().cv.employment[0];
    assert_eq!(
        (job.location.as_deref(), job.end),
        (Some("Remote"), Some(crate::date::Date::Year(2024)))
    );
}

#[test]
fn test_create_section_writes_its_file() {
    let (_dir, server) = server();
    let section = CreateSectionRequest {
        name: "skills".into(),
        title: "Skills".into(),
        layout: Layout::List,
        forms: vec![],
        after: None,
    };
    ok(&block(server.create_section(Parameters(section))));
    assert!(server.store.path("sections/skills.yml").exists());
}

#[test]
fn test_paper_tools_stop_before_the_network() {
    let (_dir, server) = server();
    let paper =
        object(json!({"title": "T", "author": "Ada Example", "date": 2020, "doi": "10.5555/x"}));
    ok(&block(server.add_entry(Parameters(AddRequest {
        section: "paper".into(),
        fields: paper,
    }))));
    let again = AddPaperRequest {
        doi: "10.5555/X".into(),
        fields: Fields::new(),
    };
    assert!(failed(&block(server.add_paper_from_doi(Parameters(again)))).contains("already there"));
    assert!(failed(&block(server.pubs_sync())).contains("no OpenAlex author id"));
    let import = ImportRequest {
        dry_run: true,
        ..ImportRequest::default()
    };
    assert!(
        failed(&block(server.pubs_import(Parameters(import)))).contains("no OpenAlex author id")
    );
}

#[test]
fn test_render_and_export_write_files() {
    let (_dir, server) = server();
    let tex = RenderRequest {
        template: "short".into(),
        format: Format::Tex,
        form: None,
        style: StyleOverride::default(),
        contact: false,
    };
    assert!(ok(&block(server.render(Parameters(tex))))["file"].is_string());
    let to = ExportRequest {
        to: Some("site.json".into()),
    };
    assert_eq!(ok(&block(server.export(Parameters(to))))["changed"], true);
}

#[test]
fn test_site_tools_list_and_build() {
    let (_dir, server) = server();
    let pages = ok(&block(server.site_pages()));
    assert_eq!(pages["pages"][0]["url"], "/");
    let request = SiteBuildRequest { no_pdf: true };
    let built = ok(&block(server.site_build(Parameters(request))));
    assert!(built["written"]["changed"].as_u64() > Some(0), "{built}");
}

//! Tests for what each MCP tool does over the library, with recorded HTTP.

use serde_json::json;

use super::*;
use crate::edit::fields::object;
use crate::fetch::recorded::Recorded;

/// A folder imported from the made-up website fixture, with the recorded
/// example author as its OpenAlex id and a hook that logs each change.
fn folder() -> (tempfile::TempDir, Store) {
    let (dir, store) = crate::testing::imported();
    let profile = std::fs::read_to_string(store.path("profile.yml")).unwrap();
    let profile = profile.replace("openalex: A0000000001", "openalex: A5000000001");
    std::fs::write(store.path("profile.yml"), profile).unwrap();
    let hook =
        "[[hooks]]\non = [\"change\", \"export\"]\nrun = \"echo \\\"$VITAE_EVENT $VITAE_ID\\\"\"\n";
    std::fs::write(store.path("vitae.toml"), hook).unwrap();
    (dir, store)
}

/// Runs `tool` on `store` with no network, hooks on.
fn call(store: &Store, tool: impl FnOnce(&Context<'_>) -> Result<Value>) -> Result<Value> {
    on_web(store, &Recorded::default(), tool)
}

/// Runs `tool` on `store` with `http`, hooks on.
fn on_web(
    store: &Store,
    http: &Recorded,
    tool: impl FnOnce(&Context<'_>) -> Result<Value>,
) -> Result<Value> {
    tool(&Context {
        store,
        http,
        hooks: true,
    })
}

/// Breaks the folder: `grants.yml` no longer reads.
fn break_folder(store: &Store) {
    std::fs::write(store.path("grants.yml"), "items: 3\n").unwrap();
}

#[test]
fn test_check_reports_ok_then_errors() {
    let (_dir, store) = folder();
    assert_eq!(call(&store, |ctx| Ok(check(ctx))).unwrap()["ok"], true);
    break_folder(&store);
    let report = call(&store, |ctx| Ok(check(ctx))).unwrap();
    assert_eq!(report["ok"], false);
    assert!(
        report["problems"][0]
            .as_str()
            .unwrap()
            .contains("grants.yml"),
        "{report}"
    );
}

#[test]
fn test_list_sections_returns_an_object_and_fails_on_a_broken_folder() {
    let (_dir, store) = folder();
    let listed = call(&store, list_sections).unwrap();
    let sections = listed["sections"].as_array().unwrap();
    assert!(sections.iter().any(|s| s["section"] == "presentations"));
    break_folder(&store);
    assert!(call(&store, list_sections).is_err());
}

/// What `describe_section` says about `section`.
fn describe(store: &Store, section: &str) -> Result<Value> {
    let request = SectionRequest {
        section: section.into(),
    };
    call(store, |ctx| describe_section(ctx, &request))
}

#[test]
fn test_describe_section_entry_fields_even_in_a_broken_folder() {
    let (_dir, store) = folder();
    break_folder(&store);
    let talk = describe(&store, "talk").unwrap();
    assert!(talk["properties"]["title"].is_object(), "{talk}");
    assert!(describe(&store, "hobbies").is_err());
}

#[test]
fn test_describe_section_adds_group_course_and_paper_fields() {
    let (_dir, store) = folder();
    let service = describe(&store, "service").unwrap();
    assert!(
        service["required"]
            .as_array()
            .unwrap()
            .contains(&json!("group")),
        "{service}"
    );
    let semester = describe(&store, "Semester").unwrap();
    assert!(
        semester["properties"]["course"].is_object() && semester["properties"]["term"].is_object()
    );
    let papers = describe(&store, "papers").unwrap();
    assert!(
        papers["properties"]["kind"]["description"]
            .as_str()
            .unwrap()
            .contains("journal")
    );
    assert!(papers["properties"]["cvreview"].is_object());
}

#[test]
fn test_query_returns_entries_in_an_object() {
    let (_dir, store) = folder();
    let request = QueryRequest {
        section: Some("talks".into()),
        since: Some(2030),
        ..QueryRequest::default()
    };
    assert_eq!(
        call(&store, |ctx| query(ctx, &request)).unwrap(),
        json!({"entries": []})
    );
    let unknown = QueryRequest {
        section: Some("hobbies".into()),
        ..QueryRequest::default()
    };
    assert!(call(&store, |ctx| query(ctx, &unknown)).is_err());
}

#[test]
fn test_query_without_a_section_filters_every_section() {
    let store = crate::testing::academic();
    let year = QueryRequest {
        year: Some(2019),
        ..QueryRequest::default()
    };
    let found = call(&store, |ctx| query(ctx, &year)).unwrap();
    let entries = found["entries"].as_array().unwrap();
    let mut sections: Vec<&str> = entries
        .iter()
        .map(|e| e["section"].as_str().unwrap())
        .collect();
    sections.dedup();
    assert!(sections.len() > 1, "{sections:?}");
    let nothing = call(&store, |ctx| query(ctx, &QueryRequest::default())).unwrap_err();
    assert!(nothing.to_string().contains("name a section"), "{nothing}");
}

#[test]
fn test_query_since_is_from_as_a_year() {
    let store = crate::testing::academic();
    let since = QueryRequest {
        section: Some("talks".into()),
        since: Some(2024),
        ..QueryRequest::default()
    };
    let from = QueryRequest {
        section: Some("talks".into()),
        from: Some(Date::Year(2024)),
        ..QueryRequest::default()
    };
    assert_eq!(
        call(&store, |ctx| query(ctx, &since)).unwrap(),
        call(&store, |ctx| query(ctx, &from)).unwrap()
    );
}

#[test]
fn test_query_refuses_a_period_that_is_not_one() {
    let store = crate::testing::academic();
    let year = |year: i32| Some(Date::Year(year));
    let refused = [
        (None, year(2024), None, Some(2024)),
        (Some(2024), None, year(2025), None),
        (None, year(2025), year(2024), None),
        (Some(2024), None, None, Some(2020)),
        (Some(99), None, None, None),
        (None, None, None, Some(99)),
        (None, None, None, Some(-5)),
    ];
    for (year, from, to, since) in refused {
        let request = QueryRequest {
            year,
            from,
            to,
            since,
            ..QueryRequest::default()
        };
        let err = call(&store, |ctx| query(ctx, &request)).unwrap_err();
        assert!(matches!(err, Error::Usage(_)), "{request:?}: {err}");
    }
}

#[test]
fn test_get_entry_finds_one_or_says_none() {
    let (_dir, store) = folder();
    let request = QueryRequest {
        section: Some("talks".into()),
        ..QueryRequest::default()
    };
    let talks = call(&store, |ctx| query(ctx, &request)).unwrap();
    let id = talks["entries"][0]["id"].as_str().unwrap().to_owned();
    let entry = EntryRequest {
        section: "talks".into(),
        id,
    };
    assert_eq!(
        call(&store, |ctx| get_entry(ctx, &entry)).unwrap()["section"],
        "presentations"
    );
    let missing = EntryRequest {
        section: "talks".into(),
        id: "nope".into(),
    };
    let err = call(&store, |ctx| get_entry(ctx, &missing)).unwrap_err();
    assert_eq!(err.to_string(), "no entry with id `nope` in presentations");
}

/// Adds a talk by Ada Example titled `title` through the tool.
fn add_talk(store: &Store, title: &str) -> Result<Value> {
    let fields = object(json!({
        "type": "Panel", "title": title, "author": "Example, Ada", "eventtitle": "Summit",
        "date": "2026-02"
    }));
    let request = AddRequest {
        section: "talk".into(),
        fields,
    };
    call(store, |ctx| add_entry(ctx, request))
}

#[test]
fn test_add_entry_returns_the_change_and_its_hooks() {
    let (_dir, store) = folder();
    let added = add_talk(&store, "Via MCP").unwrap();
    assert_eq!(added["changed"]["ids"], json!(["example2026via"]));
    assert_eq!(added["hooks"][0]["stdout"], "change example2026via\n");
    assert_eq!(added["hooks_error"], Value::Null);
}

#[test]
fn test_add_entry_refuses_unknown_fields_and_groupless_roles() {
    let (_dir, store) = folder();
    let request = AddRequest {
        section: "story".into(),
        fields: object(json!({"titel": "x"})),
    };
    assert!(
        call(&store, |ctx| add_entry(ctx, request))
            .unwrap_err()
            .to_string()
            .contains("no field `titel`")
    );
    let role = object(json!({"name": "Board", "level": "U", "start": 2020}));
    let request = AddRequest {
        section: "service".into(),
        fields: role,
    };
    assert!(
        call(&store, |ctx| add_entry(ctx, request))
            .unwrap_err()
            .to_string()
            .contains("needs a `group`")
    );
}

#[test]
fn test_add_entry_reports_an_unreadable_settings_file() {
    let (_dir, store) = folder();
    std::fs::write(store.path("vitae.toml"), "[[hooks]\n").unwrap();
    let err = add_talk(&store, "Settings").unwrap_err().to_string();
    assert!(
        err.contains("vitae.toml"),
        "a broken vitae.toml fails the folder check: {err}"
    );
}

#[test]
fn test_update_entry_sets_pushes_and_removes() {
    let (_dir, store) = folder();
    add_talk(&store, "Via MCP").unwrap();
    let request = |set: Value, push: Value| UpdateRequest {
        section: "talks".into(),
        id: "example2026via".into(),
        set: object(set),
        push: object(push),
    };
    let dates = request(
        json!({"eventdates": "February 2, 2026", "author": "A"}),
        json!({}),
    );
    call(&store, |ctx| update_entry(ctx, dates)).unwrap();
    let unset = request(json!({"author": null}), json!({}));
    call(&store, |ctx| update_entry(ctx, unset)).unwrap();
    assert!(
        call(&store, |ctx| update_entry(
            ctx,
            request(json!({}), json!({}))
        ))
        .is_err()
    );
    let talks = store.load().unwrap().cv.talks;
    let talk = talks.iter().find(|t| t.key == "example2026via").unwrap();
    assert_eq!(
        (talk.event_dates.as_deref(), talk.speakers.len()),
        (Some("February 2, 2026"), 0)
    );
}

#[test]
fn test_update_entry_pushes_onto_lists() {
    let (_dir, store) = folder();
    let job = object(json!({"title": "Dev", "org": "Acme", "start": 2020}));
    call(&store, |ctx| {
        add_entry(
            ctx,
            AddRequest {
                section: "job".into(),
                fields: job,
            },
        )
    })
    .unwrap();
    let push = UpdateRequest {
        section: "jobs".into(),
        id: "dev-2020".into(),
        set: Fields::new(),
        push: object(json!({"bullets": "Shipped it"})),
    };
    call(&store, |ctx| update_entry(ctx, push)).unwrap();
    let jobs = store.load().unwrap().cv.employment;
    assert_eq!(
        jobs.iter().find(|j| j.id == "dev-2020").unwrap().bullets,
        ["Shipped it"]
    );
}

#[test]
fn test_end_entry_with_a_date_without_one_and_a_bad_one() {
    let (_dir, store) = folder();
    let job = object(json!({"title": "Dev", "org": "Acme", "start": 2020}));
    call(&store, |ctx| {
        add_entry(
            ctx,
            AddRequest {
                section: "job".into(),
                fields: job,
            },
        )
    })
    .unwrap();
    let end = |date: Option<&str>| EndRequest {
        section: "jobs".into(),
        id: "dev-2020".into(),
        date: date.map(str::to_owned),
    };
    assert!(call(&store, |ctx| end_entry(ctx, &end(Some("someday")))).is_err());
    call(&store, |ctx| end_entry(ctx, &end(None))).unwrap();
    let jobs = store.load().unwrap().cv.employment;
    let ended = jobs.iter().find(|j| j.id == "dev-2020").unwrap().end;
    assert_eq!(ended, Some(Date::Year(crate::date::this_year())));
}

#[test]
fn test_create_section_writes_it_and_refuses_reserved_names() {
    let (_dir, store) = folder();
    let request = |name: &str| CreateSectionRequest {
        name: name.into(),
        title: "Skills".into(),
        layout: Layout::Categories,
        forms: vec![],
        after: None,
    };
    let created = call(&store, |ctx| create_section(ctx, request("skills"))).unwrap();
    assert_eq!(created["changed"]["files"], json!(["sections/skills.yml"]));
    assert!(call(&store, |ctx| create_section(ctx, request("semester"))).is_err());
}

#[test]
fn test_hooks_stay_quiet_when_off() {
    let (_dir, store) = folder();
    let ctx = Context {
        store: &store,
        http: &Recorded::default(),
        hooks: false,
    };
    let fields =
        object(json!({"type": "Panel", "title": "Quiet", "eventtitle": "E", "date": 2026}));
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
fn test_cut_keeps_short_output_and_cuts_long() {
    let ran = |stdout: String| Ran {
        command: "x".into(),
        status: hooks::Status::Exited { code: 0 },
        stdout,
        stderr: String::new(),
    };
    assert_eq!(cut(ran("short".into())).stdout, "short");
    let long = cut(ran("é".repeat(MAX_OUTPUT)));
    assert!(long.stdout.len() <= MAX_OUTPUT + 8 && long.stdout.ends_with("[cut]\n"));
}

#[test]
fn test_add_paper_from_doi_adds_it() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let doi = AddPaperRequest {
        doi: "10.5555/2024.1001".into(),
        fields: object(json!({"venueshort": "ECCE 2024"})),
    };
    let added = on_web(&store, &http, |ctx| add_paper_from_doi(ctx, doi)).unwrap();
    assert_eq!(added["changed"]["ids"], json!(["example2024testing"]));
}

/// The OpenAlex ids `pubs_import` lists as new in a dry run.
fn listed(store: &Store, http: &Recorded) -> Vec<String> {
    let dry = ImportRequest {
        dry_run: true,
        ..ImportRequest::default()
    };
    let listed = on_web(store, http, |ctx| pubs_import(ctx, &dry)).unwrap();
    let new = listed["new"].as_array().unwrap().iter();
    new.map(|w| w["openalex"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn test_pubs_import_dry_run_lists_and_writes_nothing() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let before = std::fs::read_to_string(store.path("publications.bib")).unwrap();
    assert_eq!(
        listed(&store, &http),
        [
            "W4000000001",
            "W4000000003",
            "W4000000004",
            "W4000000005",
            "W4000000006"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(store.path("publications.bib")).unwrap(),
        before
    );
}

#[test]
fn test_pubs_import_picks_by_id_or_url_and_refuses_unknown_ids() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let one = ImportRequest {
        works: Some(vec!["https://openalex.org/W4000000004".into()]),
        ..ImportRequest::default()
    };
    let imported = on_web(&store, &http, |ctx| pubs_import(ctx, &one)).unwrap();
    assert_eq!(imported["changed"]["ids"], json!(["example2021workshop"]));
    let unknown = ImportRequest {
        works: Some(vec!["W9".into(), "W4000000004".into()]),
        ..ImportRequest::default()
    };
    let err = on_web(&store, &http, |ctx| pubs_import(ctx, &unknown)).unwrap_err();
    assert_eq!(err.to_string(), "not among the new works: W9, W4000000004");
}

#[test]
fn test_pubs_import_everything_then_nothing_new() {
    let (_dir, store) = folder();
    let http = Recorded::example_author();
    let all = on_web(&store, &http, |ctx| {
        pubs_import(ctx, &ImportRequest::default())
    })
    .unwrap();
    assert_eq!(all["changed"]["ids"].as_array().unwrap().len(), 5);
    let again = on_web(&store, &http, |ctx| {
        pubs_import(ctx, &ImportRequest::default())
    })
    .unwrap();
    assert_eq!(again, json!({"found": 5, "new": []}));
}

#[test]
fn test_render_writes_tex_and_keeps_contact_apart() {
    let (_dir, store) = folder();
    let tex = |contact| RenderRequest {
        template: "short".into(),
        format: Format::Tex,
        contact,
        ..RenderRequest::default()
    };
    let rendered = call(&store, |ctx| render(ctx, &tex(false))).unwrap();
    assert!(
        rendered["file"].as_str().unwrap().ends_with("-short.tex"),
        "{rendered}"
    );
    let private = call(&store, |ctx| render(ctx, &tex(true))).unwrap();
    assert!(
        private["file"]
            .as_str()
            .unwrap()
            .ends_with("-short-contact.tex"),
        "{private}"
    );
    assert_eq!(private["hooks"], json!([]));
    std::fs::remove_file(store.path("private.yml")).unwrap();
    let err = call(&store, |ctx| render(ctx, &tex(true))).unwrap_err();
    assert!(err.to_string().contains("need a private.yml"), "{err}");
}

#[test]
fn test_export_returns_the_snapshot() {
    let (_dir, store) = folder();
    let snapshot = call(&store, |ctx| export(ctx, &ExportRequest::default())).unwrap();
    assert_eq!(snapshot["schema_version"], 2);
}

#[test]
fn test_export_writes_json_in_the_folder_and_fires_once() {
    let (dir, store) = folder();
    let to = ExportRequest {
        to: Some("public/site.json".into()),
    };
    let written = call(&store, |ctx| export(ctx, &to)).unwrap();
    assert_eq!(written["file"], json!(dir.path().join("public/site.json")));
    assert_eq!(
        (
            written["changed"].as_bool(),
            written["hooks"][0]["stdout"].as_str()
        ),
        (Some(true), Some("export \n"))
    );
    let again = call(&store, |ctx| export(ctx, &to)).unwrap();
    assert_eq!(
        (again["changed"].as_bool(), again["hooks"].clone()),
        (Some(false), json!([]))
    );
}

#[test]
fn test_export_refuses_other_files() {
    let (_dir, store) = folder();
    let not_json = ExportRequest {
        to: Some("notes.txt".into()),
    };
    assert!(
        call(&store, |ctx| export(ctx, &not_json))
            .unwrap_err()
            .to_string()
            .contains("not a .json file")
    );
    std::fs::write(store.path("other.json"), "{\"mine\": true}").unwrap();
    let other = ExportRequest {
        to: Some("other.json".into()),
    };
    assert!(
        call(&store, |ctx| export(ctx, &other))
            .unwrap_err()
            .to_string()
            .contains("something other")
    );
    assert_eq!(
        std::fs::read_to_string(store.path("other.json")).unwrap(),
        "{\"mine\": true}"
    );
}

#[test]
fn test_export_refuses_paths_outside_the_folder() {
    let (dir, store) = folder();
    let elsewhere = dir.path().parent().unwrap().join("vitae-escaped.json");
    for to in [
        elsewhere.clone(),
        PathBuf::from("../vitae-escaped.json"),
        PathBuf::from("public/../../vitae-escaped.json"),
    ] {
        let request = ExportRequest { to: Some(to) };
        let err = call(&store, |ctx| export(ctx, &request)).unwrap_err();
        assert!(err.to_string().contains("outside the data folder"), "{err}");
    }
    assert!(!elsewhere.exists());
}

#[cfg(unix)]
#[test]
fn test_export_refuses_a_path_that_leaves_through_a_symlink() {
    let (dir, store) = folder();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("site")).unwrap();
    let file = outside.path().join("target.json");
    std::os::unix::fs::symlink(&file, dir.path().join("linked.json")).unwrap();
    for to in ["site/vitae.json", "linked.json"] {
        let request = ExportRequest {
            to: Some(PathBuf::from(to)),
        };
        let err = call(&store, |ctx| export(ctx, &request)).unwrap_err();
        assert!(
            err.to_string().contains("through a symbolic link"),
            "{to}: {err}"
        );
    }
    assert!(!outside.path().join("vitae.json").exists() && !file.exists());
}

#[test]
fn test_render_takes_a_form_and_a_style() {
    let (_dir, store) = folder();
    let request: RenderRequest = serde_json::from_value(json!({
        "template": "long",
        "format": "tex",
        "form": "short",
        "style": {"look": "fancy", "palette": "plum", "colors": {"accent": "#123456"}},
    }))
    .unwrap();
    let rendered = call(&store, |ctx| render(ctx, &request)).unwrap();
    let file = rendered["file"].as_str().unwrap();
    assert!(
        file.ends_with("-long-short-fancy-plum-custom.tex"),
        "{file}"
    );
    let tex = std::fs::read_to_string(file).unwrap();
    assert!(tex.contains(r"\definecolor{accent}{HTML}{123456}"));
}

#[test]
fn test_render_takes_a_period_and_sections_and_fires_no_hooks() {
    let (_dir, store) = folder();
    let hook = "[[hooks]]\non = [\"render\"]\nrun = \"echo rendered\"\n";
    crate::testing::put(&store, "vitae.toml", hook);
    let request: RenderRequest = serde_json::from_value(json!({
        "template": "long",
        "format": "tex",
        "year": 2025,
        "sections": ["papers", "talks"],
    }))
    .unwrap();
    let rendered = call(&store, |ctx| render(ctx, &request)).unwrap();
    let file = rendered["file"].as_str().unwrap();
    assert!(
        file.ends_with("-long-2025-publications-presentations.tex"),
        "{file}"
    );
    assert_eq!(rendered["hooks"], json!([]), "{rendered}");
    let usual = RenderRequest {
        template: "long".into(),
        format: Format::Tex,
        ..RenderRequest::default()
    };
    let rendered = call(&store, |ctx| render(ctx, &usual)).unwrap();
    assert_eq!(rendered["hooks"][0]["stdout"], "rendered\n", "{rendered}");
}

#[test]
fn test_render_md_returns_the_text_as_well() {
    let (_dir, store) = folder();
    let request = RenderRequest {
        template: "long".into(),
        format: Format::Md,
        ..RenderRequest::default()
    };
    let rendered = call(&store, |ctx| render(ctx, &request)).unwrap();
    let file = rendered["file"].as_str().unwrap();
    assert!(file.ends_with("-long.md"), "{file}");
    let text = rendered["text"].as_str().unwrap();
    assert_eq!(text, std::fs::read_to_string(file).unwrap());
    assert!(text.starts_with("# "), "{text}");
    let tex = RenderRequest {
        format: Format::Tex,
        ..request
    };
    assert_eq!(
        call(&store, |ctx| render(ctx, &tex)).unwrap().get("text"),
        None
    );
}

#[test]
fn test_render_md_text_never_holds_contact_details() {
    let (_dir, store) = folder();
    let public = RenderRequest {
        template: "long".into(),
        format: Format::Md,
        ..RenderRequest::default()
    };
    let rendered = call(&store, |ctx| render(ctx, &public)).unwrap();
    let text = rendered["text"].as_str().unwrap();
    assert!(
        !text.contains("ada@example.com") && !text.contains("mailto:"),
        "{text}"
    );
    let contact = RenderRequest {
        contact: true,
        ..public
    };
    let rendered = call(&store, |ctx| render(ctx, &contact)).unwrap();
    assert!(
        rendered["file"]
            .as_str()
            .unwrap()
            .ends_with("-long-contact.md")
    );
    assert_eq!(
        rendered.get("text"),
        None,
        "contact details stay in the file"
    );
}

#[test]
fn test_render_refuses_a_period_that_is_not_one() {
    let (_dir, store) = folder();
    let bad = RenderRequest {
        template: "long".into(),
        year: Some(2019),
        to: Some(Date::Year(2020)),
        ..RenderRequest::default()
    };
    let err = call(&store, |ctx| render(ctx, &bad)).unwrap_err();
    assert!(matches!(err, Error::Usage(_)), "{err}");
}

#[test]
fn test_render_request_rejects_unknown_fields_and_defaults_the_rest() {
    for bad in [
        json!({"template": "long", "tex_only": true}),
        json!({"template": "long", "style": {"font": "serif"}}),
        json!({"template": "long", "style": {"colors": {"background": "FFFFFF"}}}),
        json!({"template": "long", "format": "docx"}),
        json!({"template": "long", "form": "medium"}),
        json!({"template": "long", "since": 2024}),
    ] {
        assert!(
            serde_json::from_value::<RenderRequest>(bad.clone()).is_err(),
            "{bad}"
        );
    }
    let request: RenderRequest = serde_json::from_value(json!({"template": "long"})).unwrap();
    assert_eq!((request.format, request.form), (Format::Pdf, None));
    let markdown: RenderRequest =
        serde_json::from_value(json!({"template": "long", "format": "markdown"})).unwrap();
    assert_eq!(markdown.format, Format::Md);
    assert!(request.style.is_empty() && !request.contact);
    assert_eq!(request.sections.len(), 0);
    assert_eq!((request.year, request.from, request.to), (None, None, None));
}

#[test]
fn test_render_options_lists_palettes_and_the_style() {
    let (_dir, store) = folder();
    let options = call(&store, render_options).unwrap();
    assert_eq!(options["palettes"].as_array().unwrap().len(), 6);
    assert_eq!(options["style"]["look"], "plain");
    assert_eq!(options["palette"], "ink");
    assert_eq!(options["templates"][0]["name"], "long");
}

/// [`folder`] with one page of its own and a hook that says when a site
/// build changed something.
fn site_folder() -> (tempfile::TempDir, Store) {
    let (dir, store) = folder();
    crate::testing::put(
        &store,
        "site/pages/lab.md",
        "---\ntitle: The Lab\nnav: 9\n---\nHi\n",
    );
    let hook = "[[hooks]]\non = [\"site\"]\nrun = \"echo built\"\n";
    std::fs::write(store.path("vitae.toml"), hook).unwrap();
    (dir, store)
}

#[test]
fn test_site_pages_lists_built_in_and_own_pages() {
    let (_dir, store) = site_folder();
    let listed = call(&store, site_pages).unwrap();
    let pages = listed["pages"].as_array().unwrap();
    assert_eq!(
        pages[0],
        json!({"url": "/", "title": "About", "built_in": "home", "source": null, "menu": 1})
    );
    let lab = pages.iter().find(|page| page["url"] == "/lab/").unwrap();
    assert_eq!(
        (&lab["source"], &lab["built_in"], &lab["menu"]),
        (&json!("site/pages/lab.md"), &json!(null), &json!(9))
    );
    assert_eq!(pages.last().unwrap()["url"], "/404.html");
}

#[test]
fn test_site_build_writes_the_configured_folder_and_fires_once() {
    let (dir, store) = site_folder();
    let request = SiteBuildRequest { no_pdf: true };
    let built = call(&store, |ctx| site_build(ctx, &request)).unwrap();
    assert_eq!(built["out"], json!(dir.path().join("out/site")));
    assert!(built["pages"].as_array().unwrap().contains(&json!("/lab/")));
    assert!(built["written"]["changed"].as_u64() > Some(0), "{built}");
    assert_eq!(built["hooks"][0]["stdout"], "built\n");
    assert!(dir.path().join("out/site/lab/index.html").is_file());
    let again = call(&store, |ctx| site_build(ctx, &request)).unwrap();
    assert_eq!(
        (&again["written"]["changed"], &again["hooks"]),
        (&json!(0), &json!([]))
    );
}

#[cfg(unix)]
#[test]
fn test_site_build_refuses_an_output_folder_linked_out() {
    let (_dir, store) = site_folder();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(store.path("out")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), store.path("out/site")).unwrap();
    let request = SiteBuildRequest { no_pdf: true };
    let err = call(&store, |ctx| site_build(ctx, &request)).unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
    assert!(
        std::fs::read_dir(elsewhere.path())
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn test_site_build_request_takes_no_other_fields() {
    let parsed: SiteBuildRequest = serde_json::from_value(json!({})).unwrap();
    assert!(!parsed.no_pdf);
    assert!(serde_json::from_value::<SiteBuildRequest>(json!({"out": "/tmp/x"})).is_err());
}

#[test]
fn test_site_build_refuses_a_private_value_without_showing_it() {
    let (dir, store) = site_folder();
    crate::testing::put(&store, "private.yml", "phone: 555-0199\n");
    crate::testing::put(&store, "site/pages/call.md", "Call 555-0199\n");
    let request = SiteBuildRequest { no_pdf: true };
    let err = call(&store, |ctx| site_build(ctx, &request))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("call/index.html") && !err.contains("555-0199"),
        "{err}"
    );
    assert!(!dir.path().join("out/site").exists(), "nothing written");
}

#[cfg(unix)]
#[test]
fn test_site_build_refuses_a_parent_folder_linked_out() {
    let (_dir, store) = site_folder();
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), store.path("out")).unwrap();
    let request = SiteBuildRequest { no_pdf: true };
    let err = call(&store, |ctx| site_build(ctx, &request)).unwrap_err();
    assert!(err.to_string().contains("symbolic link"), "{err}");
    assert!(
        std::fs::read_dir(elsewhere.path())
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn test_site_build_refuses_an_output_folder_outside_the_data_folder() {
    let (dir, store) = site_folder();
    std::fs::write(store.path("vitae.toml"), "[site]\nout = \"../escaped\"\n").unwrap();
    let request = SiteBuildRequest { no_pdf: true };
    let err = call(&store, |ctx| site_build(ctx, &request)).unwrap_err();
    assert!(err.to_string().contains("site.out"), "{err}");
    assert!(!dir.path().parent().unwrap().join("escaped").exists());
}

#[test]
fn test_site_pages_shows_a_replaced_built_in_page_and_leaves_hidden_ones_out() {
    let (_dir, store) = site_folder();
    crate::testing::put(&store, "site/pages/cv.md", "# Mine\n");
    std::fs::write(store.path("vitae.toml"), "[site]\nhide = [\"teaching\"]\n").unwrap();
    let listed = call(&store, site_pages).unwrap();
    let pages = listed["pages"].as_array().unwrap();
    let cv = pages.iter().find(|page| page["url"] == "/cv/").unwrap();
    assert_eq!(
        (&cv["built_in"], &cv["source"], &cv["title"], &cv["menu"]),
        (
            &json!("cv"),
            &json!("site/pages/cv.md"),
            &json!("CV"),
            &json!(7)
        )
    );
    assert!(pages.iter().all(|page| page["url"] != "/teaching/"));
}

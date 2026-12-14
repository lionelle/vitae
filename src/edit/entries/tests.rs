//! Tests for adding, updating and ending entries in the YAML sections: ids,
//! newest-first order, service groups, and the errors each refusal names.

use serde_json::json;

use super::*;
use crate::edit::fields::object;
use crate::model::custom::{CustomEntry, CustomSection, Layout};
use crate::model::presentations::Talk;

/// A talk dated `date`, with id `id`.
fn talk(id: &str, date: &str) -> Talk {
    let mut talk: Talk = fields::build(&object(json!({
        "type": "Keynote", "title": format!("Talk {id}"), "event": "Conf", "date": date
    })))
    .unwrap();
    talk.id = id.into();
    talk
}

/// A CV with two talks (2024, 2020), a service group and a custom section.
fn cv() -> Cv {
    let mut cv = Cv::default();
    cv.presentations.talks = vec![talk("new", "2024"), talk("old", "2020")];
    cv.service = serde_norway::from_str(
        "- group: University\n  roles:\n  - {id: senate, name: Senate, level: University, start: 2020}\n",
    )
    .unwrap();
    cv.custom = vec![CustomSection {
        name: "skills".into(),
        title: "Skills".into(),
        layout: Layout::Categories,
        forms: vec![],
        after: None,
        site: true,
        entries: vec![],
    }];
    cv
}

/// The ids of the talks in `cv`, in order.
fn talk_ids(cv: &Cv) -> Vec<&str> {
    cv.presentations
        .talks
        .iter()
        .map(|t| t.id.as_str())
        .collect()
}

/// Fields for a talk titled `title` on `date`.
fn new_talk(title: &str, date: &str) -> Fields {
    object(json!({"type": "Panel", "title": title, "event": "Expo", "date": date}))
}

#[test]
fn test_add_assigns_id_and_keeps_newest_first() {
    let mut cv = cv();
    let id = add(
        &mut cv,
        &Section::Presentations,
        new_talk("Middle", "2022-05"),
    )
    .unwrap();
    assert_eq!(id, "middle-2022");
    assert_eq!(talk_ids(&cv), ["new", "middle-2022", "old"]);
    add(&mut cv, &Section::Presentations, new_talk("Newest", "2025")).unwrap();
    add(&mut cv, &Section::Presentations, new_talk("Oldest", "2001")).unwrap();
    assert_eq!(talk_ids(&cv)[0], "newest-2025");
    assert_eq!(talk_ids(&cv)[4], "oldest-2001");
}

#[test]
fn test_add_avoids_taken_ids_and_keeps_given_ones() {
    let mut cv = cv();
    let first = add(&mut cv, &Section::Presentations, new_talk("Same", "2023")).unwrap();
    let second = add(&mut cv, &Section::Presentations, new_talk("Same", "2023")).unwrap();
    assert_eq!(
        (first.as_str(), second.as_str()),
        ("same-2023", "same-2023-2")
    );
    let mut given = new_talk("Other", "2023");
    given.insert("id".into(), json!("chosen"));
    assert_eq!(
        add(&mut cv, &Section::Presentations, given).unwrap(),
        "chosen"
    );
}

#[test]
fn test_add_reports_bad_fields_with_section() {
    let mut cv = cv();
    let err = add(
        &mut cv,
        &Section::Presentations,
        object(json!({"titel": "x"})),
    );
    let err = err.unwrap_err().to_string();
    assert!(err.starts_with("presentations: no field `titel`"), "{err}");
    let missing = add(
        &mut cv,
        &Section::Presentations,
        object(json!({"title": "x"})),
    );
    assert!(missing.unwrap_err().to_string().contains("missing field"));
}

#[test]
fn test_add_service_role_needs_group_and_creates_new_ones() {
    let mut cv = cv();
    let role = || object(json!({"name": "Board", "level": "Community", "start": 2021}));
    let err = add(&mut cv, &Section::Service, role())
        .unwrap_err()
        .to_string();
    assert_eq!(err, "service: a role needs a `group`, such as University");
    let mut existing = role();
    existing.insert(GROUP.into(), json!("University"));
    assert_eq!(
        add(&mut cv, &Section::Service, existing).unwrap(),
        "board-2021"
    );
    let mut new = role();
    new.insert(GROUP.into(), json!("Community"));
    assert_eq!(
        add(&mut cv, &Section::Service, new).unwrap(),
        "board-2021-2"
    );
    let groups: Vec<_> = cv
        .service
        .iter()
        .map(|g| (g.group.as_str(), g.roles.len()))
        .collect();
    assert_eq!(groups, [("University", 2), ("Community", 1)]);
}

#[test]
fn test_add_group_only_for_service_and_empty_service_message() {
    let mut cv = Cv::default();
    let mut talk = new_talk("T", "2020");
    talk.insert(GROUP.into(), json!("X"));
    let err = add(&mut cv, &Section::Presentations, talk).unwrap_err();
    assert_eq!(err.to_string(), "presentations: no field `group`");
    let role = object(json!({"name": "Board", "level": "Community", "start": 2021}));
    let err = add(&mut cv, &Section::Service, role)
        .unwrap_err()
        .to_string();
    assert!(err.ends_with("(where it was held)"), "{err}");
}

#[test]
fn test_add_custom_profile_and_publication_sections() {
    let mut cv = cv();
    let skills = Section::Custom("skills".into());
    let entry = object(json!({"label": "Languages", "items": ["Rust"]}));
    assert_eq!(add(&mut cv, &skills, entry).unwrap(), "languages");
    let degree = object(json!({"degree": "PhD", "field": "CS", "school": "U", "date": 2010}));
    assert_eq!(
        add(&mut cv, &Section::Education, degree).unwrap(),
        "phd-2010"
    );
    let paper = add(&mut cv, &Section::Publications, Fields::new());
    assert!(paper.unwrap_err().to_string().contains("not YAML"));
    let gone = add(&mut cv, &Section::Custom("gone".into()), Fields::new());
    assert!(matches!(gone, Err(Error::NotFound { .. })));
}

#[test]
fn test_insert_at_undated_entries_go_last() {
    let entries = vec![CustomEntry::default(), CustomEntry::default()];
    assert_eq!(insert_at(&entries, &CustomEntry::default()), 2);
}

#[test]
fn test_update_sets_fields_and_may_rename() {
    let mut cv = cv();
    let set = [Op::Set("when".into(), json!("May 1-2"))];
    assert_eq!(
        update(&mut cv, &Section::Presentations, "old", &set).unwrap(),
        "old"
    );
    assert_eq!(cv.presentations.talks[1].when.as_deref(), Some("May 1-2"));
    let rename = [Op::Set("id".into(), json!("renamed"))];
    let renamed = update(&mut cv, &Section::Presentations, "old", &rename).unwrap();
    assert_eq!(renamed, "renamed");
    let unset = [Op::Unset("id".into())];
    assert_eq!(
        update(&mut cv, &Section::Presentations, "renamed", &unset).unwrap(),
        "renamed"
    );
}

#[test]
fn test_update_refuses_missing_entries_and_bad_changes() {
    let mut cv = cv();
    let missing = update(&mut cv, &Section::Presentations, "nope", &[]);
    assert_eq!(
        missing.unwrap_err().to_string(),
        "no entry with id `nope` in presentations"
    );
    let unset = [Op::Unset("title".into())];
    let err = update(&mut cv, &Section::Presentations, "new", &unset).unwrap_err();
    assert!(err.to_string().contains("missing field `title`"), "{err}");
    let group = [Op::Set(GROUP.into(), json!("X"))];
    let err = update(&mut cv, &Section::Presentations, "new", &group).unwrap_err();
    assert_eq!(err.to_string(), "presentations: no field `group`");
}

#[test]
fn test_update_service_group_moves_role_and_drops_empty_group() {
    let mut cv = cv();
    let to = |name: &str| [Op::Set(GROUP.into(), json!(name))];
    update(&mut cv, &Section::Service, "senate", &to("Community")).unwrap();
    let groups: Vec<_> = cv
        .service
        .iter()
        .map(|g| (g.group.as_str(), g.roles.len()))
        .collect();
    assert_eq!(groups, [("Community", 1)]);
    update(&mut cv, &Section::Service, "senate", &to("Community")).unwrap();
    assert_eq!(cv.service.len(), 1);
    let bad = [Op::Set(GROUP.into(), json!(3))];
    assert!(update(&mut cv, &Section::Service, "senate", &bad).is_err());
}

#[test]
fn test_schema_and_field_names() {
    let names = field_names(&Section::Presentations).unwrap();
    assert_eq!(names[..3], ["id", "type", "speakers"]);
    let roles = field_names(&Section::Service).unwrap();
    assert!(roles.contains(&"end".to_owned()) && !roles.contains(&GROUP.to_owned()));
    let schema = schema(&Section::Teaching).unwrap();
    assert_eq!(schema["title"], "Course");
    assert!(field_names(&Section::Publications).is_err());
}

#[test]
fn test_add_reaches_certifications_advising_and_grants() {
    let mut cv = Cv::default();
    let cert = object(json!({"name": "Safety", "issuer": "Example Board", "date": 2021}));
    assert_eq!(
        add(&mut cv, &Section::Certifications, cert).unwrap(),
        "safety"
    );
    let committee = object(json!({"student": "Jo Doe", "degree": "PhD", "role": "Member"}));
    add(&mut cv, &Section::Advising, committee).unwrap();
    assert_eq!(cv.advising.committees[0].student, "Jo Doe");
    let grant = object(json!({"title": "Seed Grant", "year": 2022}));
    assert_eq!(
        add(&mut cv, &Section::Grants, grant).unwrap(),
        "seed-grant-2022"
    );
}

#[test]
fn test_add_news_assigns_ids_newest_first() {
    let mut cv = Cv::default();
    let story = |title: &str, date: &str| {
        object(
            json!({"title": title, "url": "https://example.org/", "source": "Weekly", "date": date}),
        )
    };
    let old = add(&mut cv, &Section::News, story("Old Story", "2020")).unwrap();
    let new = add(&mut cv, &Section::News, story("New Story", "2025-06")).unwrap();
    assert_eq!(
        (old.as_str(), new.as_str()),
        ("old-story-2020", "new-story-2025")
    );
    let ids: Vec<&str> = cv.news.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["new-story-2025", "old-story-2020"]);
    let missing = object(json!({"title": "No Source", "url": "https://example.org/"}));
    let err = add(&mut cv, &Section::News, missing)
        .unwrap_err()
        .to_string();
    assert!(err.contains("news") && err.contains("source"), "{err}");
}

#[test]
fn test_add_and_update_reach_projects() {
    let mut cv = Cv::default();
    let project = object(
        json!({"title": "Queue Tools", "role": "lead", "start": 2021, "links": [{"label": "Docs", "url": "/q/"}]}),
    );
    let id = add(&mut cv, &Section::Projects, project).unwrap();
    assert_eq!(id, "queue-tools-2021");
    assert!(
        field_names(&Section::Projects)
            .unwrap()
            .iter()
            .any(|f| f == "end")
    );
    update(
        &mut cv,
        &Section::Projects,
        &id,
        &[Op::Set("end".into(), json!(2024))],
    )
    .unwrap();
    assert!(!cv.projects[0].is_current() && cv.projects[0].links[0].label == "Docs");
}

#[test]
fn test_group_for_a_missing_role_is_not_found() {
    let mut groups = cv().service;
    let err = group(&mut groups, Target::Entry("nope")).unwrap_err();
    assert_eq!(err.to_string(), "no entry with id `nope` in service");
}

/// A position from `start` to `end` (ongoing without one).
fn position(id: &str, start: i32, end: Option<i32>) -> crate::model::Position {
    let mut fields = object(json!({"title": id, "org": "Acme", "start": start}));
    if let Some(end) = end {
        fields.insert("end".into(), json!(end));
    }
    let mut position: crate::model::Position = fields::build(&fields).unwrap();
    position.id = id.into();
    position
}

#[test]
fn test_insert_at_puts_ongoing_entries_first() {
    let jobs = vec![
        position("now", 2020, None),
        position("before", 2012, Some(2019)),
    ];
    assert_eq!(insert_at(&jobs, &position("ended", 2015, Some(2023))), 1);
    assert_eq!(insert_at(&jobs, &position("newer", 2024, None)), 0);
    assert_eq!(insert_at(&jobs, &position("same", 2012, Some(2019))), 2);
    assert_eq!(insert_at(&jobs, &position("old", 2001, Some(2002))), 2);
}

/// The service groups of `cv`, each with its role ids in order.
fn group_ids(cv: &Cv) -> Vec<(&str, Vec<&str>)> {
    let mut groups = Vec::new();
    for group in &cv.service {
        let ids = group.roles.iter().map(|r| r.id.as_str()).collect();
        groups.push((group.group.as_str(), ids));
    }
    groups
}

/// Fields for a service role in `group`.
fn role(group: &str, role: Value) -> Fields {
    let mut fields = object(role);
    fields.insert(GROUP.into(), json!(group));
    fields
}

#[test]
fn test_update_service_group_moves_role_into_date_order() {
    let mut cv = cv();
    let board = json!({"name": "Board", "level": "Community", "start": 2010, "end": 2012});
    add(&mut cv, &Section::Service, role("Community", board)).unwrap();
    let club = json!({"name": "Club", "level": "Community", "start": 2024});
    add(&mut cv, &Section::Service, role("Elsewhere", club)).unwrap();
    let to = [Op::Set(GROUP.into(), json!("Community"))];
    update(&mut cv, &Section::Service, "senate", &to).unwrap();
    let expected = [
        ("Community", vec!["senate", "board-2010"]),
        ("Elsewhere", vec!["club-2024"]),
    ];
    assert_eq!(group_ids(&cv), expected);
}

#[test]
fn test_add_offering_keeps_terms_newest_first() {
    let course = "- {id: cs-1, title: Intro, school: U, offerings: [{term: Fall 2026}, {term: Fall 2024}]}\n";
    let mut cv = Cv {
        teaching: serde_norway::from_str(course).unwrap(),
        ..Cv::default()
    };
    add_offering(&mut cv, "cs-1", &object(json!({"term": "Spring 2025"}))).unwrap();
    add_offering(&mut cv, "cs-1", &object(json!({"term": "Spring 2027"}))).unwrap();
    let terms: Vec<String> = cv.teaching[0]
        .offerings
        .iter()
        .map(|o| o.term.to_string())
        .collect();
    assert_eq!(
        terms,
        ["Spring 2027", "Fall 2026", "Spring 2025", "Fall 2024"]
    );
    let missing = add_offering(&mut cv, "nope", &object(json!({"term": "Fall 2020"})));
    assert!(matches!(missing, Err(Error::NotFound { .. })));
    let bad = add_offering(&mut cv, "cs-1", &object(json!({"term": "Autumn"}))).unwrap_err();
    assert!(bad.to_string().starts_with("teaching: `cs-1`:"), "{bad}");
}

#[test]
fn test_update_errors_name_the_entry() {
    let mut cv = cv();
    let err = update(
        &mut cv,
        &Section::Presentations,
        "old",
        &[Op::Unset("event".into())],
    );
    let err = err.unwrap_err().to_string();
    assert!(
        err.starts_with("presentations: `old`: missing field `event`"),
        "{err}"
    );
}

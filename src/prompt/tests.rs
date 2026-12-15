//! Tests for `vitae add`'s questions: built from an entry type's JSON Schema,
//! asked through a scripted `Ask`.

use serde_json::json;

use super::script::Script;
use super::*;
use crate::date::Date;
use crate::edit::SEMESTER;

/// A made-up entry with a question of every simple kind: the shape talks
/// had in YAML.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[expect(dead_code, reason = "only its JSON Schema is used")]
struct Sample {
    /// What kind (`Keynote`, `Panelist`).
    #[serde(rename = "type")]
    kind: String,
    /// The speakers.
    #[serde(default)]
    speakers: Option<String>,
    /// The title.
    title: String,
    /// Put the title in quotation marks.
    #[serde(default)]
    quoted: bool,
    /// The event.
    event: String,
    /// When.
    date: Date,
    /// How the date reads.
    #[serde(default)]
    when: Option<String>,
}

/// The JSON Schema of a [`Sample`].
fn sample_schema() -> Value {
    serde_json::to_value(schemars::schema_for!(Sample)).unwrap()
}

#[test]
fn test_questions_for_each_simple_kind() {
    let questions = questions(&sample_schema());
    let found: Vec<(&str, bool, Kind)> = questions
        .iter()
        .map(|q| (q.field.as_str(), q.required, q.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("type", true, Kind::Text),
            ("speakers", false, Kind::Text),
            ("title", true, Kind::Text),
            ("quoted", false, Kind::Flag),
            ("event", true, Kind::Text),
            ("date", true, Kind::Date),
            ("when", false, Kind::Text),
        ]
    );
    assert_eq!(questions[2].help, "The title.");
}

#[test]
fn test_questions_kinds_for_lists_optional_dates_and_nested_objects() {
    use crate::model::employment::Position;
    let schema = serde_json::to_value(schemars::schema_for!(Position)).unwrap();
    let questions = questions(&schema);
    let kind = |field: &str| questions.iter().find(|q| q.field == field).map(|q| q.kind);
    assert_eq!(kind("end"), Some(Kind::Date));
    assert_eq!(kind("bullets"), Some(Kind::List));
    assert_eq!(kind("site"), None);
    assert_eq!(kind("short"), None);
    assert_eq!(super::questions(&json!({})), []);
}

#[test]
fn test_interview_asks_open_questions_and_skips_empty_answers() {
    let mut script = Script::new(&[
        "Keynote", "", "On Tests", "yes", "Conf", "Fal 2024", "2024-03", "",
    ]);
    let mut fields = Fields::new();
    interview(
        &mut script,
        &questions(&sample_schema()),
        &mut fields,
        false,
    )
    .unwrap();
    assert_eq!(
        Value::Object(fields),
        json!({"type": "Keynote", "title": "On Tests", "quoted": true, "event": "Conf", "date": "2024-03"})
    );
    assert!(script.asked[0].starts_with("type (What kind"));
}

#[test]
fn test_interview_required_only_and_given_fields() {
    let mut script = Script::new(&["Panel", "Expo", "2020"]);
    let mut fields = Fields::new();
    fields.insert("title".into(), json!("Given"));
    interview(&mut script, &questions(&sample_schema()), &mut fields, true).unwrap();
    assert_eq!(fields.len(), 4);
    assert_eq!(script.asked.len(), 3);
}

#[test]
fn test_interview_reads_list_lines_until_empty() {
    let question = Question {
        field: "bullets".into(),
        help: String::new(),
        required: false,
        kind: Kind::List,
    };
    let mut script = Script::new(&["one", "two", ""]);
    let mut fields = Fields::new();
    interview(&mut script, &[question], &mut fields, false).unwrap();
    assert_eq!(fields["bullets"], json!(["one", "two"]));
    assert_eq!(script.asked[0], "bullets, one per line");
}

/// A CV with one course and one service group.
fn cv() -> Cv {
    Cv {
        teaching: serde_norway::from_str("- {id: cs-1, title: Intro, school: U}\n").unwrap(),
        service: serde_norway::from_str("- group: University\n").unwrap(),
        ..Cv::default()
    }
}

#[test]
fn test_ask_entry_semester_picks_course_then_term() {
    let mut script = Script::new(&["0", "Fall 2026", "online"]);
    let mut fields = Fields::new();
    ask_entry(&mut script, &cv(), "Semester", &mut fields, false).unwrap();
    assert_eq!(
        Value::Object(fields),
        json!({"course": "cs-1", "term": "Fall 2026", "note": "online"})
    );
}

#[test]
fn test_ask_entry_service_existing_and_new_group() {
    let mut script = Script::new(&["0", "Senate", "University", "2020", "", ""]);
    let mut fields = Fields::new();
    ask_entry(&mut script, &cv(), "service", &mut fields, true).unwrap();
    assert_eq!(fields[GROUP], "University");
    assert_eq!(fields["start"], "2020");
    let mut script = Script::new(&["1", "Community", "Board", "2021"]);
    let mut fields = Fields::new();
    fields.insert("name".into(), json!("x"));
    ask_entry(&mut script, &cv(), "roles", &mut fields, true).unwrap();
    assert_eq!(fields["level"], "Board");
    assert_eq!(fields[GROUP], "Community");
}

#[test]
fn test_ask_entry_skips_known_course_and_group_and_unknown_section_fails() {
    let mut fields = Fields::new();
    fields.insert(COURSE.into(), json!("cs-1"));
    fields.insert("term".into(), json!("Fall 2020"));
    ask_entry(&mut Script::default(), &cv(), SEMESTER, &mut fields, true).unwrap();
    let mut no_courses = Fields::new();
    no_courses.insert("term".into(), json!("Fall 2020"));
    ask_entry(
        &mut Script::default(),
        &Cv::default(),
        SEMESTER,
        &mut no_courses,
        true,
    )
    .unwrap();
    assert!(!no_courses.contains_key(COURSE));
    let err = ask_entry(
        &mut Script::default(),
        &cv(),
        "hobbies",
        &mut Fields::new(),
        true,
    );
    assert!(err.is_err());
}

#[test]
fn test_ask_entry_paper_asks_bibtex_fields() {
    let answers = [
        "journal",
        "On Tests",
        "Example, Ada",
        "2024",
        "",
        "J. Tests",
        "",
        "",
        "",
        "",
    ];
    let mut script = Script::new(&answers);
    let mut fields = Fields::new();
    ask_entry(&mut script, &cv(), "paper", &mut fields, false).unwrap();
    assert_eq!(
        Value::Object(fields),
        json!({"kind": "journal", "title": "On Tests", "author": "Example, Ada", "date": "2024", "journal": "J. Tests"})
    );
    assert!(script.asked[0].starts_with("kind (conference, abstract,"));
}

#[test]
fn test_ask_entry_talk_asks_its_bibtex_fields_and_no_kind() {
    let answers = [
        "Panelist",
        "On Panels",
        "",
        "Expo",
        "Springfield",
        "2024-11-07",
        "",
    ];
    let mut script = Script::new(&answers);
    let mut fields = Fields::new();
    ask_entry(&mut script, &cv(), "talk", &mut fields, false).unwrap();
    assert_eq!(
        Value::Object(fields),
        json!({"type": "Panelist", "title": "On Panels", "eventtitle": "Expo", "venue": "Springfield", "date": "2024-11-07"})
    );
    assert!(script.asked[0].starts_with("type (What kind"));
    assert_eq!(script.asked.len(), 7);
}

#[test]
fn test_ask_entry_custom_section_uses_its_entry_fields() {
    let mut cv = cv();
    cv.custom = vec![crate::testing::custom_section(
        "skills",
        "title: Skills\nlayout: categories\n",
    )];
    let mut script = Script::new(&["Languages", "Rust", "", "", "", "", "", "", "", ""]);
    let mut fields = Fields::new();
    ask_entry(&mut script, &cv, "skill", &mut fields, false).unwrap();
    assert_eq!(fields["label"], "Languages");
    assert_eq!(fields["items"], json!(["Rust"]));
}

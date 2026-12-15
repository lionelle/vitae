//! Tests for what each form keeps and how it orders sections.

use super::*;
use crate::model::bib;
use crate::model::custom::CustomSection;

/// The year the fixture's "recent" is measured from.
const YEAR: i32 = 2026;

/// The made-up fixture CV, publications and talks included.
fn cv() -> Cv {
    let imported = crate::import::from_website(&crate::testing::website()).unwrap();
    let mut cv = imported.cv;
    let parsed = bib::parse(&imported.bib);
    (cv.publications, cv.talks) = (parsed.publications, parsed.talks);
    cv
}

/// The document for `form` of `cv` with default settings.
fn doc(cv: &Cv, form: Form) -> Document {
    doc_with(cv, &Settings::default(), form, None)
}

/// The document for `form` with these settings and contact details.
fn doc_with(cv: &Cv, settings: &Settings, form: Form, private: Option<&Private>) -> Document {
    document(&inputs(
        cv,
        settings,
        form,
        private,
        Period::default(),
        &[],
        &settings.style.resolve(),
    ))
}

/// The document for `form` of `cv`, keeping only `period` and `only`.
fn doc_in(cv: &Cv, settings: &Settings, form: Form, period: Period, only: &[Section]) -> Document {
    document(&inputs(
        cv,
        settings,
        form,
        None,
        period,
        only,
        &settings.style.resolve(),
    ))
}

/// What a render of `form` gives the view, in the fixture's year.
fn inputs<'a>(
    cv: &'a Cv,
    settings: &'a Settings,
    form: Form,
    private: Option<&'a Private>,
    period: Period,
    only: &'a [Section],
    style: &'a crate::style::Style,
) -> Inputs<'a> {
    Inputs {
        cv,
        settings,
        form,
        year: YEAR,
        private,
        style,
        period,
        only,
    }
}

/// The kinds of the document's sections, in order (custom ones by title).
fn kinds(doc: &Document) -> Vec<String> {
    doc.sections
        .iter()
        .map(|block| match block {
            Block::Custom { title, .. } => title.clone(),
            other => serde_json::to_value(other).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_owned(),
        })
        .collect()
}

/// The block of `kind` in `doc`.
fn block<'a>(doc: &'a Document, kind: &str) -> &'a Block {
    doc.sections
        .iter()
        .find(|b| serde_json::to_value(b).unwrap()["kind"] == kind)
        .unwrap()
}

/// A user-defined section for `forms`, placed after `after`.
fn custom(name: &str, forms: Vec<Form>, after: Option<&str>) -> CustomSection {
    let entry = crate::model::custom::CustomEntry {
        label: Some("Languages".into()),
        items: vec!["Rust".into(), "Python".into()],
        ..Default::default()
    };
    CustomSection {
        name: name.into(),
        title: name.to_uppercase(),
        layout: Layout::Categories,
        forms,
        after: after.map(str::to_owned),
        site: true,
        entries: vec![entry],
    }
}

#[test]
fn test_long_form_has_every_section_in_academic_order() {
    let doc = doc(&cv(), Form::Long);
    let shown = academic_order().filter(|section| !section.is_opt_in());
    let names: Vec<String> = shown.map(|section| section.name().to_owned()).collect();
    assert_eq!(kinds(&doc), names);
    let Block::Publications { items, title } = block(&doc, "publications") else {
        panic!()
    };
    assert_eq!(title, "Publications");
    let numbers: Vec<usize> = items.iter().map(|n| n.number).collect();
    assert_eq!(numbers, [4, 3, 2, 1], "newest first, unreviewed left out");
}

#[test]
fn test_long_form_details() {
    let doc = doc(&cv(), Form::Long);
    let Block::Education {
        degrees,
        certifications,
        ..
    } = block(&doc, "education")
    else {
        panic!()
    };
    assert_eq!(
        degrees[0].details[0],
        "Dissertation: “Spacing and Recall in Introductory Programming”"
    );
    assert_eq!(certifications.len(), 1);
    let Block::Teaching {
        summary, schools, ..
    } = block(&doc, "teaching")
    else {
        panic!()
    };
    assert!(summary.is_some());
    assert_eq!(
        schools[0].courses[0].details.last().unwrap(),
        "Taught: Fall 2023 (40 students); Spring 2024"
    );
    let Block::Service { groups, .. } = block(&doc, "service") else {
        panic!()
    };
    assert_eq!(groups[0].roles[0].details, ["Meets monthly"]);
}

#[test]
fn test_short_form_sections_positions_and_publications() {
    let doc = doc(&cv(), Form::Short);
    let expected = [
        "education",
        "employment",
        "teaching",
        "publications",
        "presentations",
        "service",
    ];
    assert_eq!(kinds(&doc), expected);
    let Block::Employment { positions, title } = block(&doc, "employment") else {
        panic!()
    };
    assert_eq!((title.as_str(), positions.len()), ("Current Positions", 1));
    let Block::Publications { items, .. } = block(&doc, "publications") else {
        panic!()
    };
    let texts: Vec<String> = items.iter().map(|n| n.citation.to_plain()).collect();
    assert_eq!(
        items.len(),
        3,
        "2018 journal is neither recent nor awarded: {texts:?}"
    );
}

#[test]
fn test_short_form_keeps_current_roles_without_notes() {
    let doc = doc(&cv(), Form::Short);
    let Block::Service { groups, .. } = block(&doc, "service") else {
        panic!()
    };
    let roles: Vec<&Row> = groups.iter().flat_map(|g| &g.roles).collect();
    let titles: Vec<&str> = roles.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "(College) Curriculum Committee, Chair",
            "(Community) Coding Club, Mentor"
        ]
    );
    assert!(roles.iter().all(|r| r.details.is_empty()));
}

#[test]
fn test_short_form_trims_bullets_and_teaching() {
    let mut cv = cv();
    cv.employment[0].bullets = (1..=5).map(|i| format!("b{i}")).collect();
    let doc = doc(&cv, Form::Short);
    let Block::Employment { positions, .. } = block(&doc, "employment") else {
        panic!()
    };
    assert_eq!(positions[0].bullets, ["b1", "b2", "b3"]);
    let Block::Teaching {
        summary, schools, ..
    } = block(&doc, "teaching")
    else {
        panic!()
    };
    assert_eq!(*summary, None);
    assert!(
        schools
            .iter()
            .flat_map(|s| &s.courses)
            .all(|c| c.details.is_empty())
    );
    let Block::Education {
        certifications,
        degrees,
        ..
    } = block(&doc, "education")
    else {
        panic!()
    };
    assert_eq!(certifications.len(), 0);
    assert!(degrees.iter().all(|d| d.details.is_empty()));
}

#[test]
fn test_short_override_forces_entries_in_and_out() {
    let mut cv = cv();
    cv.employment[1].short = Some(true);
    cv.employment[0].short = Some(false);
    let doc = doc(&cv, Form::Short);
    let Block::Employment { positions, .. } = block(&doc, "employment") else {
        panic!()
    };
    assert_eq!(positions[0].title, "Instructor");
}

/// `doc`'s contact lines, as plain text.
fn contact_lines(doc: &Document) -> Vec<String> {
    doc.person
        .contact_lines
        .iter()
        .map(Rich::to_plain)
        .collect()
}

/// The ORCID line of the fixture.
const ORCID: &str = "ORCID 0000-0000-0000-0000";

/// The fixture with a location, and contact details for `--contact`.
fn contactable() -> (Cv, Private) {
    let mut cv = cv();
    cv.profile.location = Some("Springfield".into());
    let private = Private {
        phone: Some("555-0100".into()),
        email: Some("ada@example.com".into()),
        address: vec!["1 Main St".into(), "Springfield".into()],
    };
    (cv, private)
}

#[test]
fn test_contact_lines_without_contact_are_public_only() {
    let (cv, _) = contactable();
    let long = doc_with(&cv, &Settings::default(), Form::Long, None);
    assert_eq!(contact_lines(&long), ["ada.example.com", ORCID]);
    let resume = doc_with(&cv, &Settings::default(), Form::Resume, None);
    assert_eq!(contact_lines(&resume), ["Springfield", "ada.example.com"]);
}

#[test]
fn test_contact_lines_with_contact_per_form() {
    let (cv, private) = contactable();
    let short = doc_with(&cv, &Settings::default(), Form::Short, Some(&private));
    let want = [
        "555-0100",
        "ada@example.com",
        "1 Main St",
        "Springfield",
        "ada.example.com",
        ORCID,
    ];
    assert_eq!(contact_lines(&short), want);
    let resume = doc_with(&cv, &Settings::default(), Form::Resume, Some(&private));
    let want = [
        "Springfield",
        "555-0100",
        "ada@example.com",
        "ada.example.com",
    ];
    assert_eq!(contact_lines(&resume), want);
}

#[test]
fn test_resume_form_order_and_contents() {
    let mut cv = cv();
    cv.profile.summary = Some("Builds things.".into());
    cv.profile.location = Some("Springfield".into());
    cv.custom.push(custom("skills", vec![Form::Resume], None));
    cv.custom.push(custom("long-only", vec![Form::Long], None));
    let private = Private {
        email: Some("ada@example.com".into()),
        ..Private::default()
    };
    let doc = doc_with(&cv, &Settings::default(), Form::Resume, Some(&private));
    assert_eq!(kinds(&doc), ["employment", "SKILLS", "education"]);
    let Block::Employment { positions, title } = block(&doc, "employment") else {
        panic!()
    };
    assert_eq!((title.as_str(), positions.len()), ("Experience", 2));
    assert_eq!(doc.person.summary.as_deref(), Some("Builds things."));
    assert_eq!(
        doc.person.contact_line.to_plain(),
        "Springfield  |  ada@example.com  |  ada.example.com"
    );
    let Block::Education { certifications, .. } = block(&doc, "education") else {
        panic!()
    };
    assert_eq!(certifications.len(), 1);
}

#[test]
fn test_configured_order_and_custom_after() {
    let mut cv = cv();
    cv.custom
        .push(custom("skills", vec![Form::Long], Some("teaching")));
    cv.custom
        .push(custom("extra", vec![Form::Long, Form::Short], None));
    let mut settings = Settings::default();
    settings.cv.order = vec!["talks".into(), "education".into(), "hobbies".into()];
    let doc = doc_with(&cv, &settings, Form::Long, None);
    assert_eq!(
        kinds(&doc),
        [
            "presentations",
            "education",
            "employment",
            "teaching",
            "SKILLS",
            "publications",
            "advising",
            "grants",
            "service",
            "EXTRA"
        ]
    );
}

#[test]
fn test_empty_sections_are_left_out() {
    let cv = Cv {
        profile: crate::model::Profile {
            name: "A".into(),
            ..Default::default()
        },
        ..Cv::default()
    };
    let doc = doc(&cv, Form::Long);
    assert_eq!(kinds(&doc), Vec::<String>::new());
    assert_eq!(doc.person.headline, Vec::<String>::new());
}

#[test]
fn test_person_header_links_and_headline() {
    let mut cv = cv();
    let doc = doc(&cv, Form::Long);
    assert_eq!(
        doc.person.headline,
        ["Associate Teaching Professor, College of Computing"]
    );
    assert_eq!(
        doc.person.website.as_ref().unwrap().label,
        "ada.example.com"
    );
    assert_eq!(
        doc.person.orcid.as_ref().unwrap().url,
        "https://orcid.org/0000-0000-0000-0000"
    );
    assert_eq!(doc.person.contact, None);
    assert_eq!(doc.person.summary, None, "the summary is for the résumé");
    cv.profile.headline = Some("Professor".into());
    assert_eq!(
        doc_with(&cv, &Settings::default(), Form::Long, None)
            .person
            .headline,
        ["Professor"]
    );
}

#[test]
fn test_resume_headline_falls_back_to_first_current_position() {
    let mut cv = cv();
    cv.employment[0].site_role = None;
    let doc = doc(&cv, Form::Resume);
    assert_eq!(
        doc.person.headline,
        ["Associate Teaching Professor, Example University"]
    );
    let academic = doc_with(&cv, &Settings::default(), Form::Long, None);
    assert_eq!(academic.person.headline, Vec::<String>::new());
}

/// A dated custom entry: a membership since 2010.
fn membership() -> CustomEntry {
    CustomEntry {
        title: Some("Member".into()),
        org: Some("ACM".into()),
        start: Some(crate::date::Date::Year(2010)),
        details: vec!["d".into()],
        ..Default::default()
    }
}

#[test]
fn test_custom_row_dated_and_list() {
    let row = custom_row(Layout::Dated, &membership());
    let parts = (
        row.title.as_str(),
        row.label.as_deref(),
        row.when.as_deref(),
    );
    assert_eq!(parts, ("Member", Some("ACM"), Some("2010 – Current")));
    let dated = CustomEntry {
        date: Some(crate::date::Date::Year(2012)),
        ..membership()
    };
    assert_eq!(
        custom_row(Layout::List, &dated).when.as_deref(),
        Some("2012")
    );
}

#[test]
fn test_custom_row_categories() {
    let skills = CustomEntry {
        label: Some("L".into()),
        items: vec!["a".into(), "b".into()],
        ..Default::default()
    };
    let row = custom_row(Layout::Categories, &skills);
    assert_eq!(
        (row.title.as_str(), row.label.as_deref()),
        ("a, b", Some("L"))
    );
}

#[test]
fn test_helpers() {
    assert_eq!(strip_scheme("https://a.com/"), "a.com");
    assert_eq!(strip_scheme("http://a.com/x"), "a.com/x");
    assert_eq!(strip_scheme("a.com"), "a.com");
    assert_eq!(strip_scheme("HTTPS://a.com/x/"), "a.com/x", "any case");
    assert!(keep(Form::Long, Some(false), false));
    assert!(!keep(Form::Short, Some(false), true));
    assert!(keep(Form::Short, None, true));
    assert_eq!(
        span_label(crate::date::Date::Year(2018), None),
        "2018 – Current"
    );
}

#[test]
fn test_resume_never_builds_academic_only_sections() {
    let cv = cv();
    let settings = Settings::default();
    let style = settings.style.resolve();
    let inputs = Inputs {
        cv: &cv,
        settings: &settings,
        form: Form::Resume,
        year: YEAR,
        private: None,
        style: &style,
        period: Period::default(),
        only: &[],
    };
    for section in Section::built_ins().filter(|s| !RESUME_ORDER.contains(s)) {
        assert_eq!(super::block(&inputs, &section, &[]), None, "{section}");
    }
    let short = Inputs {
        form: Form::Short,
        ..inputs
    };
    assert_eq!(super::block(&short, &Section::Advising, &[]), None);
    assert_eq!(super::block(&short, &Section::Grants, &[]), None);
    assert_eq!(super::block(&short, &Section::Certifications, &[]), None);
}

#[test]
fn test_schools_group_courses_and_fall_back_to_title() {
    let mut cv = cv();
    let mut second = cv.teaching[0].clone();
    second.cv_code = None;
    second.title = "Seminar".into();
    cv.teaching.insert(1, second);
    let schools = schools(&cv.teaching, false);
    let titles: Vec<&str> = schools[0]
        .courses
        .iter()
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(titles, ["Intensive Foundations of CS", "Seminar"]);
    assert_eq!(schools[0].courses[1].label, None);
    assert_eq!(schools.len(), 2);
}

#[test]
fn test_publications_bold_only_self_names() {
    let strong = |settings: &Settings| -> Vec<String> {
        let doc = doc_with(&cv(), settings, Form::Long, None);
        let Block::Publications { items, .. } = block(&doc, "publications") else {
            panic!()
        };
        let spans = items.iter().flat_map(|n| &n.citation.0);
        let strong = spans.filter(|s| s.style == crate::rich::Style::Strong);
        strong.map(|s| s.text.clone()).collect()
    };
    assert_eq!(strong(&Settings::default()), Vec::<String>::new());
    let mut settings = Settings::default();
    settings.cv.self_names = vec!["Lee Coauthor".into()];
    let bold = strong(&settings);
    assert!(
        bold.contains(&"Lee Coauthor".to_owned()) && !bold.contains(&"Ada Example".to_owned()),
        "{bold:?}"
    );
}

#[test]
fn test_order_custom_named_in_settings_order() {
    let mut cv = cv();
    cv.custom
        .push(custom("skills", vec![Form::Long], Some("service")));
    let mut settings = Settings::default();
    settings.cv.order = vec!["skills".into(), "education".into()];
    let names = kinds(&doc_with(&cv, &settings, Form::Long, None));
    assert_eq!(
        names.get(..2),
        Some(&["SKILLS".to_owned(), "education".to_owned()][..])
    );
    assert_eq!(names.iter().filter(|n| *n == "SKILLS").count(), 1);
}

#[test]
fn test_order_leaves_out_hidden_sections_in_every_form() {
    let mut cv = cv();
    let forms = vec![Form::Long, Form::Short, Form::Resume];
    cv.custom.push(custom("skills", forms, Some("grants")));
    cv.custom
        .push(custom("honors", vec![Form::Long], Some("grants")));
    let mut settings = Settings::default();
    settings.cv.hide = vec!["talks".into(), "Grants".into(), "skills".into()];
    settings.cv.order = vec!["grants".into(), "education".into()];
    let long = kinds(&doc_with(&cv, &settings, Form::Long, None));
    assert_eq!(
        long.get(..2),
        Some(&["HONORS".to_owned(), "education".to_owned()][..])
    );
    for form in [Form::Long, Form::Short, Form::Resume] {
        let names = kinds(&doc_with(&cv, &settings, form, None));
        for hidden in ["presentations", "grants", "SKILLS"] {
            assert!(!names.iter().any(|n| n == hidden), "{form:?}: {names:?}");
        }
        assert!(
            names.iter().any(|n| n == "employment"),
            "{form:?}: {names:?}"
        );
    }
    settings.cv.hide = vec!["employment".into(), "degrees".into()];
    assert_eq!(
        kinds(&doc_with(&cv, &settings, Form::Resume, None)),
        ["SKILLS"]
    );
}

#[test]
fn test_education_hidden_certifications_keep_degrees() {
    let certifications = |settings: &Settings, form| {
        let doc = doc_with(&cv(), settings, form, None);
        let Block::Education { certifications, .. } = block(&doc, "education") else {
            panic!()
        };
        certifications.len()
    };
    let mut settings = Settings::default();
    settings.cv.hide = vec!["certs".into()];
    for form in [Form::Long, Form::Resume] {
        assert_eq!(certifications(&Settings::default(), form), 1, "{form:?}");
        let doc = doc_with(&cv(), &settings, form, None);
        let Block::Education {
            degrees,
            certifications,
            ..
        } = block(&doc, "education")
        else {
            panic!()
        };
        assert!(!degrees.is_empty() && certifications.is_empty(), "{form:?}");
    }
}

/// [`cv`] with three stories: a recent one with a tag, an old one at a
/// site path, and an undated one.
fn cv_with_news() -> Cv {
    let mut cv = cv();
    cv.news = serde_norway::from_str(
        "- title: Recent\n  url: https://news.example.edu/r/\n  source: College News\n  date: 2025-03\n  tag: my student\n\
         - title: Old\n  url: /news/old/\n  source: Weekly\n  date: 2010\n\
         - title: Undated\n  url: https://example.org/u/\n  source: Weekly\n",
    )
    .unwrap();
    cv
}

#[test]
fn test_news_left_out_unless_shown() {
    let cv = cv_with_news();
    let mut settings = Settings::default();
    for show in [vec![], vec!["news".to_owned()]] {
        settings.cv.show = show;
        let resume = kinds(&doc_with(&cv, &settings, Form::Resume, None));
        assert!(!resume.contains(&"news".to_owned()), "{resume:?}");
    }
    for form in [Form::Long, Form::Short] {
        let names = kinds(&doc(&cv, form));
        assert!(!names.contains(&"news".to_owned()), "{form:?}: {names:?}");
    }
    settings.cv.hide = vec!["press".into()];
    let names = kinds(&doc_with(&cv, &settings, Form::Long, None));
    assert!(!names.contains(&"news".to_owned()), "hide wins: {names:?}");
}

/// The news rows of `form` with news shown: (title, label, url).
fn news_rows(form: Form) -> Vec<(String, Option<String>, Option<String>)> {
    let mut settings = Settings::default();
    settings.cv.show = vec!["press".into()];
    let doc = doc_with(&cv_with_news(), &settings, form, None);
    assert_eq!(kinds(&doc).last().map(String::as_str), Some("news"));
    let Block::News { title, items } = block(&doc, "news") else {
        panic!()
    };
    assert_eq!(title, "In the News");
    let row = |r: &Row| (r.title.clone(), r.label.clone(), r.url.clone());
    items.iter().map(row).collect()
}

#[test]
fn test_news_shown_long_all_short_recent() {
    let some = |text: &str| Some(text.to_owned());
    let recent = (
        "Recent".to_owned(),
        some("College News (my student)"),
        some("https://news.example.edu/r/"),
    );
    assert_eq!(
        news_rows(Form::Long),
        [
            recent.clone(),
            ("Old".to_owned(), some("Weekly"), some("/news/old/")),
            (
                "Undated".to_owned(),
                some("Weekly"),
                some("https://example.org/u/")
            ),
        ]
    );
    assert_eq!(news_rows(Form::Short), [recent]);
}

#[test]
fn test_order_places_shown_news_and_unanchored_sections_follow_it() {
    let mut cv = cv_with_news();
    cv.custom.push(custom("extra", vec![Form::Long], None));
    let mut settings = Settings::default();
    settings.cv.show = vec!["news".into()];
    let names = kinds(&doc_with(&cv, &settings, Form::Long, None));
    let tail = names.get(names.len() - 3..);
    let expected = ["service", "news", "EXTRA"].map(str::to_owned);
    assert_eq!(tail, Some(&expected[..]));
    settings.cv.order = vec!["story".into(), "education".into()];
    let names = kinds(&doc_with(&cv, &settings, Form::Long, None));
    let head = ["news", "education"].map(str::to_owned);
    assert_eq!(names.get(..2), Some(&head[..]));
}

/// A project row as the tests compare it: title, label (role and status),
/// when, url and the printed address's label.
type ProjectFields = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// The project rows of `form`, with projects shown when `show`, for a
/// current project, a finished one at a site path, and an undated one.
fn project_rows(form: Form, show: bool) -> Option<Vec<ProjectFields>> {
    let mut cv = cv();
    cv.projects = serde_norway::from_str(
        "- title: Live\n  description: Does things.\n  url: https://example.org/live/\n  role: lead\n  status: alpha\n  start: 2021\n\
         - title: Done\n  url: /projects/done/\n  status: archived\n  start: 2015\n  end: 2018\n\
         - title: Idea\n",
    )
    .unwrap();
    let mut settings = Settings::default();
    if show {
        settings.cv.show = vec!["project".into()];
    }
    let doc = doc_with(&cv, &settings, form, None);
    let found = doc.sections.iter().find_map(|b| match b {
        Block::Projects { items, .. } => Some(items.clone()),
        _ => None,
    })?;
    let row = |p: &ProjectRow| {
        (
            p.row.title.clone(),
            p.row.label.clone(),
            p.row.when.clone(),
            p.row.url.clone(),
            p.address.as_ref().map(|a| a.label.clone()),
        )
    };
    Some(found.iter().map(row).collect())
}

#[test]
fn test_projects_shown_long_all_short_current_resume_none() {
    let some = |text: &str| Some(text.to_owned());
    let live = (
        "Live".to_owned(),
        some("lead · alpha"),
        some("2021 – Current"),
        some("https://example.org/live/"),
        some("example.org/live"),
    );
    let idea = ("Idea".to_owned(), None, None, None, None);
    assert_eq!(
        project_rows(Form::Long, true).unwrap(),
        [
            live.clone(),
            (
                "Done".to_owned(),
                some("archived"),
                some("2015 – 2018"),
                some("/projects/done/"),
                None
            ),
            idea.clone()
        ]
    );
    assert_eq!(project_rows(Form::Short, true).unwrap(), [live, idea]);
    assert_eq!(project_rows(Form::Resume, true), None);
    assert_eq!(project_rows(Form::Long, false), None, "left out by default");
}

#[test]
fn test_role_and_status_joins_what_is_present_and_skips_blanks() {
    let label = |yaml: &str| {
        let project: Project = serde_norway::from_str(&format!("title: Q\n{yaml}")).unwrap();
        role_and_status(&project)
    };
    assert_eq!(
        label("role: lead\nstatus: archive\n").as_deref(),
        Some("lead · archive")
    );
    assert_eq!(label("role: lead\n").as_deref(), Some("lead"));
    assert_eq!(label("status: archive\n").as_deref(), Some("archive"));
    assert_eq!(label(""), None);
    assert_eq!(
        label("role: ''\nstatus: archive\n").as_deref(),
        Some("archive")
    );
    assert_eq!(label("role: lead\nstatus: ' '\n").as_deref(), Some("lead"));
    assert_eq!(label("role: ' '\nstatus: ''\n"), None);
}

#[test]
fn test_project_row_address_only_for_a_web_address() {
    let project = |url: Option<&str>| -> Project {
        let line = url.map_or_default(|url| format!("url: {url}\n"));
        serde_norway::from_str(&format!("title: Q\n{line}")).unwrap()
    };
    let address = project_row(&project(Some("http://example.org/q/"))).address;
    assert_eq!(
        address,
        Some(Link {
            label: "example.org/q".into(),
            url: "http://example.org/q/".into()
        }),
        "the scheme and the trailing slash go; the link keeps them"
    );
    assert_eq!(
        project_row(&project(Some("/q/"))).address,
        None,
        "a site path"
    );
    assert_eq!(project_row(&project(None)).address, None);
    let upper = project_row(&project(Some("HTTPS://Example.org/Q/"))).address;
    assert_eq!(
        upper.map(|a| a.label).as_deref(),
        Some("Example.org/Q"),
        "a scheme in any case"
    );
    assert_eq!(
        project_row(&project(Some("https:///"))).address,
        None,
        "nothing after the scheme"
    );
}

#[test]
fn test_order_lists_a_section_once() {
    let mut settings = Settings::default();
    settings.cv.order = vec!["talks".into(), "presentations".into()];
    let names = kinds(&doc_with(&cv(), &settings, Form::Long, None));
    assert_eq!(names.iter().filter(|n| *n == "presentations").count(), 1);
}

#[test]
fn test_order_custom_sections_after_one_anchor_keep_file_order() {
    let mut cv = cv();
    cv.custom
        .push(custom("awards", vec![Form::Long], Some("teaching")));
    cv.custom
        .push(custom("blogs", vec![Form::Long], Some("teaching")));
    let names = kinds(&doc(&cv, Form::Long));
    let at = names.iter().position(|n| n == "teaching").unwrap();
    assert_eq!(
        names.get(at + 1..at + 3),
        Some(&["AWARDS".to_owned(), "BLOGS".to_owned()][..])
    );
}

#[test]
fn test_order_custom_after_custom_in_any_file_order() {
    let mut cv = cv();
    cv.custom
        .push(custom("a-tools", vec![Form::Long], Some("b-skills")));
    cv.custom
        .push(custom("b-skills", vec![Form::Long], Some("teaching")));
    let names = kinds(&doc(&cv, Form::Long));
    let at = names.iter().position(|n| n == "teaching").unwrap();
    assert_eq!(
        names.get(at + 1..at + 3),
        Some(&["B-SKILLS".to_owned(), "A-TOOLS".to_owned()][..])
    );
}

#[test]
fn test_custom_block_resume_ignores_short_false() {
    let mut cv = cv();
    let mut section = custom("skills", vec![Form::Resume, Form::Short], None);
    section.entries[0].short = Some(false);
    cv.custom.push(section);
    assert!(kinds(&doc(&cv, Form::Resume)).contains(&"SKILLS".to_owned()));
    assert!(!kinds(&doc(&cv, Form::Short)).contains(&"SKILLS".to_owned()));
}

#[test]
fn test_schools_keep_code_as_label() {
    let rows = schools(&cv().teaching, false);
    let first = &rows[0].courses[0];
    assert_eq!(
        (first.label.as_deref(), first.title.as_str()),
        (Some("CS 5001/5003"), "Intensive Foundations of CS")
    );
}

#[test]
fn test_document_a_period_keeps_what_fell_in_it_and_names_it() {
    let settings = Settings::default();
    let doc = doc_in(&cv(), &settings, Form::Long, Period::year(2025), &[]);
    assert_eq!(kinds(&doc), ["employment", "publications", "service"]);
    assert_eq!(doc.person.headline.last().map(String::as_str), Some("2025"));
    let Block::Publications { items, .. } = block(&doc, "publications") else {
        panic!()
    };
    let numbers: Vec<usize> = items.iter().map(|n| n.number).collect();
    assert_eq!(numbers, [1], "numbered within the period");
    let all_time = doc_in(&cv(), &settings, Form::Long, Period::default(), &[]);
    assert!(!all_time.person.headline.contains(&"2025".to_owned()));
}

#[test]
fn test_document_a_period_drops_the_teaching_introduction() {
    let mut cv = cv();
    cv.teaching[0].offerings[0].term = crate::date::Date::Year(2025);
    let settings = Settings::default();
    let period = doc_in(&cv, &settings, Form::Long, Period::year(2025), &[]);
    let Block::Teaching {
        summary,
        topics,
        schools,
        ..
    } = block(&period, "teaching")
    else {
        panic!()
    };
    assert_eq!((summary, topics), (&None, &None));
    assert_eq!(schools.len(), 1);
    let whole = doc(&cv, Form::Long);
    let Block::Teaching { summary, .. } = block(&whole, "teaching") else {
        panic!()
    };
    assert!(summary.is_some());
}

#[test]
fn test_document_named_sections_show_in_cv_order_even_opt_in_ones() {
    let mut cv = cv();
    let story = "- title: Award\n  url: https://news.example.com/a\n  source: Example News\n";
    cv.news = serde_norway::from_str(story).unwrap();
    let settings = Settings::default();
    let only = [Section::News, Section::Presentations, Section::Publications];
    let doc = doc_in(&cv, &settings, Form::Long, Period::default(), &only);
    assert_eq!(kinds(&doc), ["publications", "presentations", "news"]);
}

#[test]
fn test_document_certifications_follow_a_named_education() {
    let settings = Settings::default();
    let only = [Section::Education];
    let doc = doc_in(&cv(), &settings, Form::Long, Period::default(), &only);
    let Block::Education { certifications, .. } = block(&doc, "education") else {
        panic!()
    };
    assert_eq!(certifications.len(), 1);
    let mut hidden = Settings::default();
    hidden.cv.hide = vec!["certifications".into()];
    let doc = doc_in(&cv(), &hidden, Form::Long, Period::default(), &only);
    let Block::Education { certifications, .. } = block(&doc, "education") else {
        panic!()
    };
    assert_eq!(certifications.len(), 0);
    assert_eq!(kinds(&doc), ["education"]);
}

#[test]
fn test_document_named_sections_show_hidden_ones_in_the_configured_order() {
    let mut settings = Settings::default();
    settings.cv.hide = vec!["talks".into()];
    settings.cv.order = vec!["service".into(), "publications".into()];
    let only = [
        Section::Publications,
        Section::Presentations,
        Section::Service,
    ];
    let doc = doc_in(&cv(), &settings, Form::Long, Period::default(), &only);
    assert_eq!(kinds(&doc), ["service", "publications", "presentations"]);
}

#[test]
fn test_document_a_period_follows_a_set_headline_in_every_form() {
    let mut cv = cv();
    cv.profile.headline = Some("Learning scientist".into());
    for form in Form::ALL {
        let doc = doc_in(&cv, &Settings::default(), form, Period::year(2025), &[]);
        assert_eq!(
            doc.person.headline,
            ["Learning scientist", "2025"],
            "{form:?}"
        );
    }
}

#[test]
fn test_document_certifications_named_alone_print_without_degrees() {
    let only = [Section::Certifications];
    let doc = doc_in(
        &cv(),
        &Settings::default(),
        Form::Long,
        Period::default(),
        &only,
    );
    let Block::Education {
        degrees,
        certifications,
        ..
    } = block(&doc, "education")
    else {
        panic!()
    };
    assert_eq!((degrees.len(), certifications.len()), (0, 1));
}

#[test]
fn test_document_a_period_s_short_cv_keeps_the_positions_of_then() {
    let mut cv = cv();
    cv.employment[1].short = None;
    let settings = Settings::default();
    let doc = doc_in(&cv, &settings, Form::Short, Period::year(2018), &[]);
    let Block::Employment { title, positions } = block(&doc, "employment") else {
        panic!()
    };
    assert_eq!(title, "Positions");
    let titles: Vec<&str> = positions.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Instructor"], "ended since, current then");
    let now = doc_in(&cv, &settings, Form::Short, Period::default(), &[]);
    let Block::Employment { title, positions } = block(&now, "employment") else {
        panic!()
    };
    assert_eq!(title, "Current Positions");
    assert_eq!(positions.len(), 1);
}

#[test]
fn test_unshown_names_what_a_form_never_shows() {
    let mut cv = cv();
    cv.custom = vec![custom("memberships", vec![Form::Long], None)];
    let settings = Settings::default();
    let style = settings.style.resolve();
    let named = [
        Section::Presentations,
        Section::Advising,
        Section::Grants,
        Section::Certifications,
        Section::Custom("memberships".into()),
        Section::Employment,
    ];
    let unshown = |form| {
        let inputs = inputs(
            &cv,
            &settings,
            form,
            None,
            Period::default(),
            &named,
            &style,
        );
        unshown(&inputs)
    };
    assert_eq!(unshown(Form::Long), []);
    let short = [Section::Advising, Section::Grants, Section::Certifications];
    assert_eq!(unshown(Form::Short), short);
    let resume = [Section::Presentations, Section::Advising, Section::Grants];
    assert_eq!(unshown(Form::Resume), resume);
}

#[test]
fn test_document_a_named_user_defined_section_shows_in_any_form() {
    let mut cv = cv();
    cv.custom = vec![custom("memberships", vec![Form::Long], None)];
    let only = [Section::Custom("memberships".into())];
    let doc = doc_in(
        &cv,
        &Settings::default(),
        Form::Short,
        Period::default(),
        &only,
    );
    assert_eq!(kinds(&doc), ["MEMBERSHIPS"]);
    let usual = super::document(&inputs(
        &cv,
        &Settings::default(),
        Form::Short,
        None,
        Period::default(),
        &[],
        &Settings::default().style.resolve(),
    ));
    assert!(!kinds(&usual).contains(&"MEMBERSHIPS".to_owned()));
}

/// The talks the `form` document shows, as plain text, and its note.
fn talks_of(doc: &Document) -> (Vec<String>, Option<String>) {
    match block(doc, "presentations") {
        Block::Presentations { talks, note, .. } => {
            (talks.iter().map(Rich::to_plain).collect(), note.clone())
        }
        other => panic!("not talks: {other:?}"),
    }
}

#[test]
fn test_presentations_newest_first_with_the_note_in_the_long_cv_only() {
    let mut cv = cv();
    cv.talks.reverse();
    let mut settings = Settings::default();
    settings.cv.talks_note = Some("I also give seminars.".into());
    settings.cv.self_names = vec!["Ada Example".into()];
    let (talks, note) = talks_of(&doc_with(&cv, &settings, Form::Long, None));
    assert_eq!(note.as_deref(), Some("I also give seminars."));
    assert_eq!(
        talks,
        [
            "Invited Presentation: Ada Example, “Spacing in Practice”, Example Teaching Summit, Springfield. August 3, 2026",
            "Panelist: “Bridge Programs”, Example Consortium. November 7-9, 2024",
        ]
    );
    let (_, note) = talks_of(&doc_with(&cv, &settings, Form::Short, None));
    assert_eq!(note, None);
    let year = Period::year(2026);
    let (_, note) = talks_of(&doc_in(&cv, &settings, Form::Long, year, &[]));
    assert_eq!(note, None);
}

#[test]
fn test_presentations_leave_out_unreviewed_and_honour_cvshort() {
    let mut cv = cv();
    cv.talks[0].review = true;
    let (talks, _) = talks_of(&doc(&cv, Form::Long));
    assert_eq!(talks.len(), 1);
    cv.talks[0].review = false;
    let (talks, _) = talks_of(&doc(&cv, Form::Short));
    assert_eq!(talks.len(), 2);
    cv.talks[1].short = Some(false);
    let (talks, _) = talks_of(&doc(&cv, Form::Short));
    assert_eq!(talks.len(), 1);
}

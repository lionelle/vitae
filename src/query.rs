//! Reading entries back out: `vitae list` / `vitae query` and the MCP
//! `query` tool, and the part of the CV a period keeps, for a render of it.

use serde::Serialize;

use crate::date::{Date, Period};
use crate::error::{Error, Result};
use crate::model::service::ServiceGroup;
use crate::model::teaching::Course;
use crate::model::{Cv, Entry, EntryView, Section};

/// Which entries to keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Keep entries with a span in this period (all of them when it is all
    /// time); undated entries are dropped otherwise, but for one still going
    /// in a period with no end ([`Period::keeps`]).
    pub period: Period,
    /// Keep entries with this text, ignoring case, in any field.
    pub text: Option<String>,
}

impl Filter {
    /// Whether it keeps every entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.period.is_all() && self.text.is_none()
    }
}

/// One section and how many entries it holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SectionSummary {
    /// The section's name.
    pub section: String,
    /// The heading of a user-defined section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// How many entries it holds.
    pub entries: usize,
}

/// The period a year, or a range's ends, name.
///
/// # Errors
///
/// [`Error::Usage`] when a year comes with an end, the year is not one, or
/// the period starts after it ends.
pub fn period(year: Option<i32>, from: Option<Date>, to: Option<Date>) -> Result<Period> {
    Period::of(year, from, to).map_err(Error::Usage)
}

/// The entries of `section` that pass `filter`, in file order. In a period,
/// a course is dated by its last term there; other entries keep their
/// date.
#[must_use]
pub fn query(cv: &Cv, section: &Section, filter: &Filter) -> Vec<EntryView> {
    let needle = filter.text.as_deref().map(str::to_lowercase);
    cv.views(section)
        .into_iter()
        .filter(|view| filter.period.keeps(&view.spans, view.current))
        .filter(|view| {
            needle
                .as_deref()
                .is_none_or(|needle| mentions(&view.entry, needle))
        })
        .map(|view| dated_within(view, filter.period))
        .collect()
}

/// `view` dated by the latest end among its spans that overlap `period`:
/// a course by its last term there. A span still going, or all time,
/// leaves the date as it is.
fn dated_within(mut view: EntryView, period: Period) -> EntryView {
    if !period.is_all() {
        let latest = view
            .spans
            .iter()
            .filter(|span| period.overlaps(**span))
            .filter_map(|span| span.end)
            .max_by_key(|date| date.sort_key());
        view.date = latest.or(view.date);
    }
    view
}

/// The entries of every section that pass `filter`: section by section,
/// in file order within each.
#[must_use]
pub fn query_all(cv: &Cv, filter: &Filter) -> Vec<EntryView> {
    Section::all(cv)
        .iter()
        .flat_map(|section| query(cv, section, filter))
        .collect()
}

/// `cv` with only what `period` keeps: entries with a span in it, a
/// course's terms in it (a course with none left is dropped), service
/// groups with a role left. The profile stays, but its degrees and
/// certifications are kept by date too; undated entries (advising's
/// committees and other lines) are dropped.
#[must_use]
pub fn within(cv: &Cv, period: Period) -> Cv {
    let mut kept = cv.clone();
    if !period.is_all() {
        trim(&mut kept, period);
    }
    kept
}

/// Drops from `cv` what `period` does not keep. Every field is named, so a
/// new section cannot be missed.
fn trim(cv: &mut Cv, period: Period) {
    let Cv {
        profile,
        employment,
        teaching,
        publications,
        presentations,
        service,
        advising,
        grants,
        projects,
        news,
        custom,
    } = cv;
    keep(&mut profile.education, period);
    keep(&mut profile.certifications, period);
    keep(employment, period);
    trim_courses(teaching, period);
    keep(publications, period);
    keep(&mut presentations.talks, period);
    trim_groups(service, period);
    keep(&mut advising.committees, period);
    advising.other.clear();
    keep(&mut grants.items, period);
    keep(projects, period);
    keep(news, period);
    for section in custom {
        keep(&mut section.entries, period);
    }
}

/// Keeps each course's terms in `period`, and the courses left with one.
fn trim_courses(courses: &mut Vec<Course>, period: Period) {
    for course in courses.iter_mut() {
        course
            .offerings
            .retain(|offering| period.contains(offering.term));
    }
    courses.retain(|course| !course.offerings.is_empty());
}

/// Keeps each group's roles in `period`, and the groups left with one.
fn trim_groups(groups: &mut Vec<ServiceGroup>, period: Period) {
    for group in groups.iter_mut() {
        keep(&mut group.roles, period);
    }
    groups.retain(|group| !group.roles.is_empty());
}

/// Drops the entries `period` does not keep.
fn keep<E: Entry>(entries: &mut Vec<E>, period: Period) {
    entries.retain(|entry| period.keeps(&entry.spans(), entry.ongoing()));
}

/// Every section in `cv` with its entry count.
#[must_use]
pub fn overview(cv: &Cv) -> Vec<SectionSummary> {
    Section::all(cv)
        .iter()
        .map(|section| SectionSummary {
            section: section.name().to_owned(),
            title: match section {
                Section::Custom(name) => cv.custom_section(name).map(|s| s.title.clone()),
                _ => None,
            },
            entries: cv.views(section).len(),
        })
        .collect()
}

/// Whether any string in `value` contains `needle` (already lowercase).
fn mentions(value: &serde_json::Value, needle: &str) -> bool {
    match value {
        serde_json::Value::String(text) => text.to_lowercase().contains(needle),
        serde_json::Value::Array(items) => items.iter().any(|item| mentions(item, needle)),
        serde_json::Value::Object(fields) => fields.values().any(|field| mentions(field, needle)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::presentations::{Presentations, Talk};
    use crate::model::teaching::Offering;

    /// From the start of `year` on.
    fn since(year: i32) -> Period {
        Period::new(Some(Date::Year(year)), None).unwrap()
    }

    /// The academic sample's CV.
    fn sample() -> Cv {
        crate::testing::academic().load().unwrap().cv
    }

    /// The ids of `views`.
    fn ids(views: Vec<EntryView>) -> Vec<String> {
        views.into_iter().map(|view| view.id).collect()
    }

    /// A talk with this title and date.
    fn talk(title: &str, date: &str) -> Talk {
        Talk {
            id: crate::id::base(title, None),
            kind: "Keynote".into(),
            speakers: None,
            title: title.into(),
            quoted: false,
            event: "Example Conf".into(),
            date: crate::date::Date::parse(date).unwrap(),
            when: None,
            short: None,
        }
    }

    /// A CV with three talks.
    fn cv() -> Cv {
        let talks = vec![
            talk("Spacing", "2026-03"),
            talk("Retrieval", "2022"),
            talk("Old News", "2015"),
        ];
        Cv {
            presentations: Presentations { note: None, talks },
            ..Cv::default()
        }
    }

    /// The ids `filter` keeps from the talks.
    fn talk_ids(filter: &Filter) -> Vec<String> {
        query(&cv(), &Section::Presentations, filter)
            .into_iter()
            .map(|v| v.id)
            .collect()
    }

    #[test]
    fn test_query_without_filter_keeps_file_order() {
        assert_eq!(
            talk_ids(&Filter::default()),
            ["spacing", "retrieval", "old-news"]
        );
    }

    #[test]
    fn test_query_since_is_inclusive() {
        assert_eq!(
            talk_ids(&Filter {
                period: since(2022),
                text: None
            }),
            ["spacing", "retrieval"]
        );
        assert_eq!(
            talk_ids(&Filter {
                period: since(2030),
                text: None
            }),
            Vec::<String>::new()
        );
    }

    #[test]
    fn test_query_text_ignores_case_and_searches_every_field() {
        assert_eq!(
            talk_ids(&Filter {
                period: Period::default(),
                text: Some("NEWS".into())
            }),
            ["old-news"]
        );
        assert_eq!(
            talk_ids(&Filter {
                period: Period::default(),
                text: Some("example conf".into())
            })
            .len(),
            3
        );
        let both = Filter {
            period: since(2020),
            text: Some("example".into()),
        };
        assert_eq!(talk_ids(&both), ["spacing", "retrieval"]);
    }

    #[test]
    fn test_query_since_keeps_ongoing_positions() {
        let position: crate::model::Position =
            serde_norway::from_str("id: p\ntitle: T\norg: O\nstart: 2015\n").unwrap();
        let ended = crate::model::Position {
            id: "q".into(),
            end: Some(crate::date::Date::Year(2016)),
            ..position.clone()
        };
        let cv = Cv {
            employment: vec![position, ended],
            ..Cv::default()
        };
        let found = query(
            &cv,
            &Section::Employment,
            &Filter {
                period: since(2024),
                text: None,
            },
        );
        let ids: Vec<&str> = found.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["p"]);
    }

    #[test]
    fn test_query_since_drops_undated_entries() {
        let cv = Cv::default();
        let found = query(
            &cv,
            &Section::Advising,
            &Filter {
                period: since(2000),
                text: None,
            },
        );
        assert_eq!(found, []);
    }

    #[test]
    fn test_query_all_a_year_lists_what_ran_in_it() {
        let filter = Filter {
            period: Period::year(2019),
            text: None,
        };
        let found: Vec<(String, String)> = query_all(&sample(), &filter)
            .into_iter()
            .map(|view| (view.section, view.id))
            .collect();
        let expected = [
            ("employment", "associate-professor-computer-science-2019"),
            ("employment", "assistant-professor-computer-science-2013"),
            ("publications", "okafor2019errors"),
            ("service", "graduate-admissions-committee-2015"),
            ("projects", "gradeflow-2019"),
            ("memberships", "member-2008"),
            ("memberships", "member-2014"),
        ]
        .map(|(section, id)| (section.to_owned(), id.to_owned()));
        assert_eq!(found, expected);
    }

    #[test]
    fn test_query_dates_a_course_by_its_last_term_in_the_period() {
        let mut cv = sample();
        cv.teaching[0].offerings = offerings(&["Fall 2006", "Fall 2020"]);
        let filter = Filter {
            period: Period::year(2006),
            text: None,
        };
        let found = query(&cv, &Section::Teaching, &filter);
        assert_eq!(found[0].date, Date::parse("Fall 2006").ok());
        let all = query(&cv, &Section::Teaching, &Filter::default());
        assert_eq!(all[0].date, Date::parse("Fall 2020").ok());
    }

    #[test]
    fn test_query_since_matches_the_old_year_filter() {
        let mut cv = sample();
        cv.projects
            .push(serde_norway::from_str("title: Idea\n").unwrap());
        for year in 2000..=2030 {
            let filter = Filter {
                period: since(year),
                text: None,
            };
            for section in Section::all(&cv) {
                let old: Vec<EntryView> = cv
                    .views(&section)
                    .into_iter()
                    .filter(|v| v.current || v.date.is_some_and(|d| d.year() >= year))
                    .collect();
                let new = query(&cv, &section, &filter);
                assert_eq!(ids(new), ids(old), "{section:?} since {year}");
            }
        }
    }

    #[test]
    fn test_filter_is_empty_only_without_filters() {
        assert!(Filter::default().is_empty());
        let dated = Filter {
            period: since(2023),
            text: None,
        };
        assert!(!dated.is_empty());
        let text = Filter {
            period: Period::default(),
            text: Some("x".into()),
        };
        assert!(!text.is_empty());
    }

    #[test]
    fn test_within_keeps_what_query_keeps_in_every_section() {
        let cv = sample();
        let periods = [
            Period::year(2019),
            Period::year(2024),
            since(2023),
            Period::new(None, Some(Date::Year(2015))).unwrap(),
            Period::new(Some(Date::Year(2014)), Some(Date::Year(2016))).unwrap(),
        ];
        for period in periods {
            let kept = within(&cv, period);
            let filter = Filter { period, text: None };
            for section in Section::all(&cv) {
                assert_eq!(
                    ids(kept.views(&section)),
                    ids(query(&cv, &section, &filter)),
                    "{section:?} in {period:?}"
                );
            }
        }
    }

    /// Offerings in `terms`.
    fn offerings(terms: &[&str]) -> Vec<Offering> {
        terms
            .iter()
            .map(|term| Offering {
                term: Date::parse(term).unwrap(),
                note: None,
            })
            .collect()
    }

    #[test]
    fn test_within_trims_terms_and_drops_emptied_sections() {
        let mut cv = sample();
        cv.teaching[0].offerings = offerings(&["Fall 2005", "Spring 2006", "Fall 2006"]);
        cv.advising.other = vec!["Mentored students".into()];
        let kept = within(&cv, Period::year(2006));
        let terms: Vec<String> = kept.teaching[0]
            .offerings
            .iter()
            .map(|o| o.term.to_string())
            .collect();
        assert_eq!(terms, ["Spring 2006", "Fall 2006"]);
        let emptied = (
            kept.teaching.len(),
            kept.service.len(),
            kept.advising.committees.len(),
            kept.advising.other.len(),
            kept.publications.len(),
        );
        assert_eq!(emptied, (1, 0, 0, 0, 0));
        assert_eq!(kept.profile.name, cv.profile.name);
    }

    #[test]
    fn test_within_keeps_each_course_s_terms_in_the_period() {
        let kept = within(&sample(), Period::year(2024));
        let courses: Vec<(&str, Vec<String>)> = kept
            .teaching
            .iter()
            .map(|c| {
                let terms = c.offerings.iter().map(|o| o.term.to_string()).collect();
                (c.id.as_str(), terms)
            })
            .collect();
        assert_eq!(
            courses,
            [
                ("cs-101", vec!["Fall 2024".to_owned()]),
                ("cs-201", vec!["Spring 2024".to_owned()])
            ]
        );
    }

    #[test]
    fn test_within_keeps_roles_running_in_the_period_ongoing_ones_too() {
        let kept = within(&sample(), Period::year(2024));
        let roles: Vec<Vec<&str>> = kept
            .service
            .iter()
            .map(|g| g.roles.iter().map(|r| r.id.as_str()).collect())
            .collect();
        assert_eq!(
            roles,
            [
                vec![
                    "undergraduate-curriculum-committee-2021",
                    "faculty-senate-2022"
                ],
                vec![
                    "symposium-computing-education-2020",
                    "journal-learning-systems-2023"
                ],
            ]
        );
    }

    #[test]
    fn test_within_all_time_changes_nothing() {
        let cv = sample();
        assert_eq!(within(&cv, Period::default()), cv);
    }

    #[test]
    fn test_mentions_walks_nested_values() {
        let value = serde_json::json!({"a": [1, {"b": "Deep Text"}], "c": true});
        assert!(mentions(&value, "deep"));
        assert!(!mentions(&value, "true"));
    }

    #[test]
    fn test_overview_counts_every_section() {
        let summary = overview(&cv());
        let talks = summary
            .iter()
            .find(|s| s.section == "presentations")
            .unwrap();
        assert_eq!(talks.entries, 3);
        assert_eq!(summary.len(), 11);
        assert!(summary.iter().all(|s| s.title.is_none()));
    }
}

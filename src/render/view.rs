//! What a template sees: the CV already filtered, ordered and formatted for
//! one form (long, short or résumé). Every rule about what a form keeps lives
//! here, in Rust, so templates only lay things out.

use serde::Serialize;

use crate::cite::{self, Length};
use crate::config::Settings;
use crate::date::span_label;
use crate::link::{self, MAILTO};
use crate::model::custom::{CustomEntry, CustomSection, Form, Layout};
use crate::model::profile::Degree;
use crate::model::{Course, Cv, Entry, Private, Project, Publication, Section, Story};
use crate::rich::Rich;
use crate::style::Style;

/// Built-in sections in academic CV order (projects and news only when
/// `[cv] show` names them).
const ACADEMIC_ORDER: [&str; 10] = [
    "education",
    "employment",
    "teaching",
    "publications",
    "presentations",
    "advising",
    "grants",
    "service",
    "projects",
    "news",
];

/// Built-in sections in résumé order (user-defined ones go in between).
const RESUME_ORDER: [&str; 2] = ["employment", "education"];

/// The bullets a position keeps in the short CV.
const SHORT_BULLETS: usize = 3;

/// The separator between items on the contact line.
const CONTACT_SEPARATOR: &str = "  |  ";

/// Everything one rendering needs.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// The CV.
    pub cv: &'a Cv,
    /// `vitae.toml`.
    pub settings: &'a Settings,
    /// Which form to build.
    pub form: Form,
    /// The current year, for "recent".
    pub year: i32,
    /// Contact details, only when asked for.
    pub private: Option<&'a Private>,
    /// The look and colours, settled from `vitae.toml` and the render.
    pub style: &'a Style,
}

/// The document a template renders.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Document {
    /// `long`, `short` or `resume`.
    pub form: Form,
    /// The look and its colours, from `[style]` in `vitae.toml` and the
    /// render's own choices.
    pub style: Style,
    /// Who it is about.
    pub person: Person,
    /// The sections, in order, empty ones left out.
    pub sections: Vec<Block>,
}

/// The header.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Person {
    /// Full name.
    pub name: String,
    /// After the name (`Ph.D.`).
    pub suffix: Option<String>,
    /// Lines under the name: the headline, or current roles.
    pub headline: Vec<String>,
    /// A paragraph about the person (résumé).
    pub summary: Option<String>,
    /// Public location.
    pub location: Option<String>,
    /// Website, with the scheme dropped from the label.
    pub website: Option<Link>,
    /// ORCID iD.
    pub orcid: Option<Link>,
    /// Phone, email, address: only with `--contact`.
    pub contact: Option<Private>,
    /// The contact details this form shows, one to a line, linked where a
    /// link makes sense: phone, email and address (only with `--contact`),
    /// website and ORCID in the CVs; location, phone, email (only with
    /// `--contact`) and website in the résumé.
    pub contact_lines: Vec<Rich>,
    /// The same on one line (the plain résumé's header).
    pub contact_line: Rich,
}

pub use crate::model::projects::Link;

/// One section of the document, tagged by `kind` for the template.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    /// Degrees and certifications.
    Education {
        /// Heading.
        title: String,
        /// Degrees, newest first.
        degrees: Vec<DegreeRow>,
        /// Certifications (long CV and résumé), unless `[cv] hide` names
        /// them.
        certifications: Vec<Row>,
    },
    /// Positions.
    Employment {
        /// Heading.
        title: String,
        /// Positions kept for this form.
        positions: Vec<PositionRow>,
    },
    /// Courses, grouped by school.
    Teaching {
        /// Heading.
        title: String,
        /// Introductory sentence (long CV).
        summary: Option<String>,
        /// Topics taught (long CV).
        topics: Option<String>,
        /// Schools in first-seen order.
        schools: Vec<SchoolRow>,
    },
    /// Numbered citations, newest first.
    Publications {
        /// Heading.
        title: String,
        /// Citations with their numbers.
        items: Vec<Numbered>,
    },
    /// Talks.
    Presentations {
        /// Heading.
        title: String,
        /// One line each.
        talks: Vec<Rich>,
        /// Closing note (long CV).
        note: Option<String>,
    },
    /// Committees and other advising.
    Advising {
        /// Heading.
        title: String,
        /// Opening note.
        note: Option<String>,
        /// One line each.
        items: Vec<String>,
    },
    /// Grants.
    Grants {
        /// Heading.
        title: String,
        /// Opening note.
        note: Option<String>,
        /// Grants with details.
        items: Vec<Row>,
    },
    /// Projects.
    Projects {
        /// Heading.
        title: String,
        /// Projects: `label` is the role, `details` the description, `url`
        /// the project's home.
        items: Vec<Row>,
    },
    /// News stories.
    News {
        /// Heading.
        title: String,
        /// Stories: `label` is the source (and tag), `url` the story.
        items: Vec<Row>,
    },
    /// Service roles, grouped.
    Service {
        /// Heading.
        title: String,
        /// Groups with at least one role kept.
        groups: Vec<GroupRow>,
    },
    /// A user-defined section.
    Custom {
        /// Heading.
        title: String,
        /// How to lay it out.
        layout: Layout,
        /// Entries kept for this form.
        entries: Vec<Row>,
    },
}

/// A degree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DegreeRow {
    /// `PhD`.
    pub degree: String,
    /// `Computer Science`.
    pub field: String,
    /// The school.
    pub school: String,
    /// When, as written (`Dec 2021`).
    pub when: String,
    /// Thesis, focus and committee lines (long CV).
    pub details: Vec<String>,
}

/// A position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PositionRow {
    /// Job title.
    pub title: String,
    /// Organisation, unit and location.
    pub place: String,
    /// `2022 – Current`.
    pub when: String,
    /// Bullets kept for this form.
    pub bullets: Vec<String>,
}

/// The courses taught at one school.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SchoolRow {
    /// The school.
    pub school: String,
    /// Courses: `label` is the code, `details` the bullets (long CV).
    pub courses: Vec<Row>,
}

/// A numbered citation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Numbered {
    /// Its number; the newest has the highest.
    pub number: usize,
    /// The citation.
    pub citation: Rich,
}

/// A service group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroupRow {
    /// Where.
    pub group: String,
    /// Roles kept for this form.
    pub roles: Vec<Row>,
}

/// A generic row: a heading, a label, a right-hand date and details. Each
/// block fills in the parts it uses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The main text.
    pub title: String,
    /// A label: a category (`Languages`), an organisation, a course code.
    pub label: Option<String>,
    /// Right-aligned dates.
    pub when: Option<String>,
    /// Detail lines.
    pub details: Vec<String>,
    /// Where the title (a category's label) links to: a web address, never
    /// a site path (which means nothing in a PDF).
    pub url: Option<String>,
}

/// Builds the document for `inputs.form`.
#[must_use]
pub fn document(inputs: &Inputs<'_>) -> Document {
    let sections = order(inputs)
        .iter()
        .filter_map(|name| block(inputs, name))
        .collect();
    Document {
        form: inputs.form,
        style: inputs.style.clone(),
        person: person(inputs),
        sections,
    }
}

/// Section names in the order this form shows them, each once, without
/// the ones `[cv]` leaves out (`hide`, and projects and news unless `show`
/// names them).
fn order(inputs: &Inputs<'_>) -> Vec<String> {
    let base: Vec<String> = match inputs.form {
        Form::Resume => RESUME_ORDER.iter().map(|s| (*s).to_owned()).collect(),
        _ => configured_order(&inputs.settings.cv.order, inputs.cv),
    };
    let mut names: Vec<String> = Vec::new();
    for name in base {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let pending: Vec<&CustomSection> = inputs
        .cv
        .custom
        .iter()
        .filter(|s| s.forms.contains(&inputs.form) && !names.contains(&s.name))
        .collect();
    place_custom(&mut names, pending, inputs);
    let left_out = inputs.settings.cv.left_out(inputs.cv);
    names.retain(|name| !left_out.iter().any(|section| section.name() == name));
    names
}

/// `order` (canonical names; user-defined sections included), then the
/// academic sections it leaves out, in their default order.
fn configured_order(order: &[String], cv: &Cv) -> Vec<String> {
    let configured = Section::parse_known(order, cv)
        .filter(|section| *section != Section::Certifications)
        .map(|section| section.name().to_owned());
    configured
        .chain(ACADEMIC_ORDER.iter().map(|name| (*name).to_owned()))
        .collect()
}

/// Inserts each pending user-defined section after the section its `after`
/// names, in passes, so a section after another user-defined one is placed
/// whatever the file order. Sections after the same anchor keep file order.
/// Whatever has no usable anchor goes at the end (before education on the
/// résumé).
fn place_custom(names: &mut Vec<String>, mut pending: Vec<&CustomSection>, inputs: &Inputs<'_>) {
    let mut placed: Vec<String> = Vec::new();
    loop {
        let before = pending.len();
        pending.retain(|section| !try_place(names, &mut placed, section, inputs.cv));
        if pending.len() == before {
            break;
        }
    }
    for section in pending {
        let at = match inputs.form {
            Form::Resume => names
                .iter()
                .position(|n| n == "education")
                .unwrap_or(names.len()),
            _ => names.len(),
        };
        names.insert(at, section.name.clone());
    }
}

/// Places `section` after its anchor, past sections already placed there;
/// returns whether it could.
fn try_place(
    names: &mut Vec<String>,
    placed: &mut Vec<String>,
    section: &CustomSection,
    cv: &Cv,
) -> bool {
    let after = section
        .after
        .as_deref()
        .and_then(|a| Section::parse(a, cv).ok());
    let Some(anchor) = after.and_then(|a| names.iter().position(|n| n == a.name())) else {
        return false;
    };
    let mut at = anchor + 1;
    while names.get(at).is_some_and(|n| placed.contains(n)) {
        at += 1;
    }
    names.insert(at, section.name.clone());
    placed.push(section.name.clone());
    true
}

/// The header.
fn person(inputs: &Inputs<'_>) -> Person {
    let profile = &inputs.cv.profile;
    let website = profile.website.as_ref().map(|url| Link {
        label: strip_scheme(url),
        url: url.clone(),
    });
    let orcid = profile.orcid.as_ref().map(|id| Link {
        label: format!("ORCID {id}"),
        url: format!("https://orcid.org/{id}"),
    });
    let lines = contact_lines(inputs, website.as_ref(), orcid.as_ref());
    Person {
        name: profile.name.clone(),
        suffix: profile.suffix.clone(),
        headline: headline(inputs),
        summary: profile
            .summary
            .clone()
            .filter(|_| inputs.form == Form::Resume),
        location: profile.location.clone(),
        website,
        orcid,
        contact: inputs.private.cloned(),
        contact_line: contact_line(&lines),
        contact_lines: lines,
    }
}

/// The contact lines on one line, separated.
fn contact_line(lines: &[Rich]) -> Rich {
    let mut line = Rich::default();
    for (i, item) in lines.iter().enumerate() {
        if i > 0 {
            line.plain(CONTACT_SEPARATOR);
        }
        line.append(item);
    }
    line
}

/// The contact details this form shows, one to a line (see
/// [`Person::contact_lines`]). Phone, email and address come from
/// `private.yml`, so only with `--contact`.
fn contact_lines(inputs: &Inputs<'_>, website: Option<&Link>, orcid: Option<&Link>) -> Vec<Rich> {
    let private = inputs.private;
    let cv = inputs.form != Form::Resume;
    let location = inputs.cv.profile.location.as_deref().filter(|_| !cv);
    let phone = private.and_then(|p| p.phone.as_deref());
    let email = private.and_then(|p| p.email.as_ref()).map(|e| Link {
        label: e.clone(),
        url: format!("{MAILTO}{e}"),
    });
    let address = private.filter(|_| cv).map_or(&[][..], |p| &p.address);
    let mut lines: Vec<Rich> = location.into_iter().chain(phone).map(text_line).collect();
    lines.extend(email.as_ref().map(link_line));
    lines.extend(address.iter().map(|line| text_line(line)));
    lines.extend(
        website
            .into_iter()
            .chain(orcid.filter(|_| cv))
            .map(link_line),
    );
    lines
}

/// `text` as a line of styled text.
fn text_line(text: &str) -> Rich {
    let mut rich = Rich::default();
    rich.plain(text);
    rich
}

/// `link` as a line of styled text.
fn link_line(link: &Link) -> Rich {
    let mut rich = Rich::default();
    rich.link(&link.label, &link.url);
    rich
}

/// The lines under the name: `headline` if set, else current roles.
fn headline(inputs: &Inputs<'_>) -> Vec<String> {
    if let Some(headline) = &inputs.cv.profile.headline {
        return vec![headline.clone()];
    }
    let current = inputs.cv.employment.iter().filter(|p| p.is_current());
    let roles: Vec<String> = current
        .filter_map(|p| match (&p.site_role, inputs.form) {
            (Some(site), _) => Some(format!("{}, {}", site.title, site.org)),
            (None, Form::Resume) => Some(format!("{}, {}", p.title, p.org)),
            (None, _) => None,
        })
        .collect();
    if inputs.form == Form::Resume {
        roles.into_iter().take(1).collect()
    } else {
        roles
    }
}

/// `url` without `https://` or `http://`, and without a trailing slash.
fn strip_scheme(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    rest.trim_end_matches('/').to_owned()
}

/// The block for section `name`, or `None` when this form leaves it out or
/// it would be empty.
fn block(inputs: &Inputs<'_>, name: &str) -> Option<Block> {
    let block = match name {
        "education" => Some(education(inputs)),
        "employment" => Some(employment(inputs)),
        "teaching" => teaching(inputs),
        "publications" => publications(inputs),
        "presentations" => presentations(inputs),
        "advising" => advising(inputs),
        "grants" => grants(inputs),
        "projects" => projects(inputs),
        "news" => news(inputs),
        "service" => service(inputs),
        custom => inputs
            .cv
            .custom_section(custom)
            .and_then(|s| custom_block(inputs, s)),
    }?;
    (!is_empty(&block)).then_some(block)
}

/// Whether a block has nothing to show.
fn is_empty(block: &Block) -> bool {
    match block {
        Block::Education {
            degrees,
            certifications,
            ..
        } => degrees.is_empty() && certifications.is_empty(),
        Block::Employment { positions, .. } => positions.is_empty(),
        Block::Teaching { schools, .. } => schools.is_empty(),
        Block::Publications { items, .. } => items.is_empty(),
        Block::Presentations { talks, .. } => talks.is_empty(),
        Block::Advising { items, .. } => items.is_empty(),
        Block::Grants { items, .. } | Block::Projects { items, .. } | Block::News { items, .. } => {
            items.is_empty()
        }
        Block::Service { groups, .. } => groups.is_empty(),
        Block::Custom { entries, .. } => entries.is_empty(),
    }
}

/// Whether an entry is shown. Only the short CV leaves entries out: by their
/// `short` override, else by `default`.
fn keep(form: Form, short: Option<bool>, default: bool) -> bool {
    form != Form::Short || short.unwrap_or(default)
}

/// Whether `year` falls in the recent window.
fn recent(inputs: &Inputs<'_>, year: i32) -> bool {
    let window = i32::try_from(inputs.settings.cv.recent_years).unwrap_or(i32::MAX);
    year >= inputs.year.saturating_sub(window)
}

/// Education: degrees (with thesis details in the long CV) and, outside the
/// short CV and unless `[cv] hide` names them, certifications.
fn education(inputs: &Inputs<'_>) -> Block {
    let profile = &inputs.cv.profile;
    let long = inputs.form == Form::Long;
    let degrees = profile.education.iter().map(|d| DegreeRow {
        degree: d.degree.clone(),
        field: d.field.clone(),
        school: d.school.clone(),
        when: d.date.to_string(),
        details: if long { degree_details(d) } else { Vec::new() },
    });
    let hidden = inputs
        .settings
        .cv
        .left_out(inputs.cv)
        .contains(&Section::Certifications);
    let certifications = profile
        .certifications
        .iter()
        .filter(|_| inputs.form != Form::Short && !hidden);
    let certifications = certifications.map(|c| Row {
        title: c.name.clone(),
        label: Some(c.issuer.clone()),
        when: Some(c.date.to_string()),
        details: Vec::new(),
        url: None,
    });
    Block::Education {
        title: "Education".to_owned(),
        degrees: degrees.collect(),
        certifications: certifications.collect(),
    }
}

/// A degree's thesis, focus and committee lines.
fn degree_details(degree: &Degree) -> Vec<String> {
    let label = degree.thesis_label.as_deref().unwrap_or("Thesis");
    let thesis = degree.thesis.as_ref().map(|t| format!("{label}: “{t}”"));
    let focus = degree.focus.as_ref().map(|f| format!("Focus areas: {f}"));
    let committee = degree.committee.as_ref().map(|c| format!("Committee: {c}"));
    [thesis, focus, committee].into_iter().flatten().collect()
}

/// Employment: everything in the long CV and résumé; current positions and
/// three bullets in the short CV.
fn employment(inputs: &Inputs<'_>) -> Block {
    let form = inputs.form;
    let limit = if form == Form::Short {
        SHORT_BULLETS
    } else {
        usize::MAX
    };
    let positions = inputs
        .cv
        .employment
        .iter()
        .filter(|p| keep(form, p.short, p.is_current()));
    let rows = positions.map(|p| {
        let place = [Some(&p.org), p.unit.as_ref(), p.location.as_ref()];
        let place: Vec<&str> = place.into_iter().flatten().map(String::as_str).collect();
        PositionRow {
            title: p.title.clone(),
            place: place.join(", "),
            when: span_label(p.start, p.end),
            bullets: p.bullets.iter().take(limit).cloned().collect(),
        }
    });
    let title = match form {
        Form::Long => "Employment History",
        Form::Short => "Current Positions",
        Form::Resume => "Experience",
    };
    Block::Employment {
        title: title.to_owned(),
        positions: rows.collect(),
    }
}

/// Teaching, grouped by school in first-seen order. The template joins a
/// school's courses onto one line in the short CV.
fn teaching(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let long = inputs.form == Form::Long;
    let profile = &inputs.cv.profile;
    Some(Block::Teaching {
        title: "Teaching Experience".to_owned(),
        summary: profile.teaching_summary.clone().filter(|_| long),
        topics: profile.teaching_topics.clone().filter(|_| long),
        schools: schools(&inputs.cv.teaching, long),
    })
}

/// Courses grouped by school, in first-seen order; with details when `long`.
fn schools(courses: &[Course], long: bool) -> Vec<SchoolRow> {
    let mut schools: Vec<SchoolRow> = Vec::new();
    for course in courses {
        let row = Row {
            title: course.title.clone(),
            label: course.cv_code.clone(),
            when: None,
            details: if long {
                course_details(course)
            } else {
                Vec::new()
            },
            url: None,
        };
        match schools.iter_mut().find(|s| s.school == course.school) {
            Some(school) => school.courses.push(row),
            None => schools.push(SchoolRow {
                school: course.school.clone(),
                courses: vec![row],
            }),
        }
    }
    schools
}

/// A course's bullets plus a "Taught:" line listing its offerings.
fn course_details(course: &Course) -> Vec<String> {
    let mut details = course.bullets.clone();
    let taught: Vec<String> = course
        .offerings
        .iter()
        .map(|o| match &o.note {
            Some(note) => format!("{} ({note})", o.term),
            None => o.term.to_string(),
        })
        .collect();
    if !taught.is_empty() {
        details.push(format!("Taught: {}", taught.join("; ")));
    }
    details
}

/// Publications, newest first and numbered down. Unreviewed ones are left
/// out; the short CV keeps award winners and recent papers.
fn publications(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let self_names = &inputs.settings.cv.self_names;
    let length = if inputs.form == Form::Long {
        Length::Full
    } else {
        Length::Brief
    };
    let kept = kept_publications(inputs);
    let count = kept.len();
    let items = kept.iter().enumerate().map(|(i, p)| Numbered {
        number: count - i,
        citation: cite::citation(p, self_names, length),
    });
    let title = if inputs.form == Form::Long {
        "Publications"
    } else {
        "Selected Publications"
    };
    Some(Block::Publications {
        title: title.to_owned(),
        items: items.collect(),
    })
}

/// The publications this form shows, newest first.
fn kept_publications<'a>(inputs: &Inputs<'a>) -> Vec<&'a Publication> {
    let shown = |p: &&Publication| {
        let default = p.award.is_some() || recent(inputs, p.date.year());
        keep(inputs.form, p.short, default)
    };
    inputs
        .cv
        .reviewed_publications()
        .into_iter()
        .filter(shown)
        .collect()
}

/// Talks; the short CV keeps recent ones.
fn presentations(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let file = &inputs.cv.presentations;
    let talks = file
        .talks
        .iter()
        .filter(|t| keep(inputs.form, t.short, recent(inputs, t.date.year())));
    Some(Block::Presentations {
        title: "Invited Lectures and Presentations".to_owned(),
        talks: talks.map(cite::talk).collect(),
        note: file.note.clone().filter(|_| inputs.form == Form::Long),
    })
}

/// Advising, long CV only.
fn advising(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form != Form::Long {
        return None;
    }
    let file = &inputs.cv.advising;
    let items = file
        .committees
        .iter()
        .map(Entry::summary)
        .chain(file.other.iter().cloned());
    Some(Block::Advising {
        title: "Advising".to_owned(),
        note: file.note.clone(),
        items: items.collect(),
    })
}

/// Grants, long CV only.
fn grants(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form != Form::Long {
        return None;
    }
    let file = &inputs.cv.grants;
    let items = file.items.iter().map(|g| Row {
        title: g.title.clone(),
        label: None,
        when: Some(g.year.to_string()),
        details: g.bullets.clone(),
        url: None,
    });
    let title = "Grants, Awards, and Fellowships".to_owned();
    Some(Block::Grants {
        title,
        note: file.note.clone(),
        items: items.collect(),
    })
}

/// Projects, when `[cv] show` names them: every one in the long CV, the
/// current ones (no `end`) in the short CV, none in the résumé.
fn projects(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let kept = |project: &&Project| keep(inputs.form, None, project.is_current());
    let items = inputs.cv.projects.iter().filter(kept).map(|project| Row {
        title: project.title.clone(),
        label: project.role.clone(),
        when: project.start.map(|start| span_label(start, project.end)),
        details: project.description.iter().cloned().collect(),
        url: web_link(project.url.as_deref()),
    });
    Some(Block::Projects {
        title: "Projects".to_owned(),
        items: items.collect(),
    })
}

/// News, when `[cv] show` names it: every story in the long CV, dated ones
/// from the recent years in the short CV, none in the résumé.
fn news(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let kept = |story: &&Story| {
        let recent = story.date.is_some_and(|date| recent(inputs, date.year()));
        keep(inputs.form, None, recent)
    };
    let items = inputs.cv.news.iter().filter(kept).map(|story| Row {
        title: story.title.clone(),
        label: Some(match &story.tag {
            Some(tag) => format!("{} ({tag})", story.source),
            None => story.source.clone(),
        }),
        when: story.date.map(|date| date.to_string()),
        details: Vec::new(),
        url: web_link(Some(&story.url)),
    });
    Some(Block::News {
        title: "In the News".to_owned(),
        items: items.collect(),
    })
}

/// Service by group; the short CV keeps current roles, without notes.
fn service(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let long = inputs.form == Form::Long;
    let groups = inputs.cv.service.iter().filter_map(|group| {
        let roles: Vec<Row> = group
            .roles
            .iter()
            .filter(|r| keep(inputs.form, r.short, r.is_current()))
            .map(|r| Row {
                title: r.summary(),
                label: None,
                when: Some(span_label(r.start, r.end)),
                details: if long { r.notes.clone() } else { Vec::new() },
                url: None,
            })
            .collect();
        (!roles.is_empty()).then(|| GroupRow {
            group: group.group.clone(),
            roles,
        })
    });
    Some(Block::Service {
        title: "Service".to_owned(),
        groups: groups.collect(),
    })
}

/// A user-defined section, when this form shows it.
fn custom_block(inputs: &Inputs<'_>, section: &CustomSection) -> Option<Block> {
    if !section.forms.contains(&inputs.form) {
        return None;
    }
    let entries = section
        .entries
        .iter()
        .filter(|e| keep(inputs.form, e.short, true));
    Some(Block::Custom {
        title: section.title.clone(),
        layout: section.layout,
        entries: entries.map(|e| custom_row(section.layout, e)).collect(),
    })
}

/// The link a row prints: `url` when it is a web address. A path on the
/// website means nothing in a PDF, and `vitae check` refuses anything else.
fn web_link(url: Option<&str>) -> Option<String> {
    url.filter(|url| link::is_web_address(url))
        .map(str::to_owned)
}

/// One entry of a user-defined section as a row.
fn custom_row(layout: Layout, entry: &CustomEntry) -> Row {
    let when = match (entry.date, entry.start) {
        (Some(date), _) => Some(date.to_string()),
        (None, Some(start)) => Some(span_label(start, entry.end)),
        (None, None) => None,
    };
    match layout {
        Layout::Categories => Row {
            title: entry.items.join(", "),
            label: entry.label.clone(),
            when: None,
            details: entry.details.clone(),
            url: web_link(entry.url.as_deref()),
        },
        Layout::List | Layout::Dated => Row {
            title: entry.title.clone().unwrap_or_default(),
            label: entry.org.clone(),
            when,
            details: entry.details.clone(),
            url: web_link(entry.url.as_deref()),
        },
    }
}

#[cfg(test)]
mod tests;

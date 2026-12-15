//! What a template sees: the CV already filtered, ordered and formatted for
//! one form (long, short or résumé). Every rule about what a form keeps lives
//! here, in Rust, so templates only lay things out.

use serde::Serialize;

use crate::cite::{self, Length};
use crate::config::Settings;
use crate::date::{Period, span_label};
use crate::link::{MAILTO, after_scheme, is_web_address};
use crate::model::custom::{CustomEntry, CustomSection, Form, Layout};
use crate::model::profile::Degree;
use crate::model::{Course, Cv, Entry, Link, Private, Project, Publication, Section, Story};
use crate::rich::Rich;
use crate::style::Style;

/// Built-in sections in résumé order (user-defined ones go in between).
const RESUME_ORDER: [Section; 2] = [Section::Employment, Section::Education];

/// The bullets a position keeps in the short CV.
const SHORT_BULLETS: usize = 3;

/// The separator between items on the contact line.
const CONTACT_SEPARATOR: &str = "  |  ";

/// Between a project's role and its status (`lead · archive`), as the
/// website's project cards print them.
const ROLE_STATUS_SEPARATOR: &str = " · ";

/// Everything one rendering needs.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// The CV.
    pub cv: &'a Cv,
    /// `vitae.toml`.
    pub settings: &'a Settings,
    /// Which form to build.
    pub form: Form,
    /// The year "recent" counts back from: this year, or a period's last
    /// year when that is earlier.
    pub year: i32,
    /// Contact details, only when asked for.
    pub private: Option<&'a Private>,
    /// The look and colours, settled from `vitae.toml` and the render.
    pub style: &'a Style,
    /// Only what falls in this period; all time by default.
    pub period: Period,
    /// Only these sections, even opt-in or hidden ones; the form's own when
    /// empty.
    pub only: &'a [Section],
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
    /// Lines under the name: the headline, or current roles; then the
    /// period's label, when the render keeps one.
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
        /// Introductory sentence (long CV, all time).
        summary: Option<String>,
        /// Topics taught (long CV, all time).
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
        /// Closing note (long CV, all time).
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
        /// Projects: `label` is the role and status, `details` the
        /// description, `url` the project's home, and `address` that home as
        /// the CV prints it.
        items: Vec<ProjectRow>,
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
    /// Where the title (a category's label) links to, as `vitae check`
    /// passed it: a web address or a path on the website. Each language's
    /// `url` filter decides what it links: TeX and Markdown only a web
    /// address (a site path means nothing in a file), HTML both.
    pub url: Option<String>,
}

/// A project's row, and its home printed at the end of its description (on
/// a line of its own without one): a link on paper is invisible, so the
/// address shows as well as linking the title.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProjectRow {
    /// Its title, role (`label`), dates, description (`details`) and `url`,
    /// at the top level, as every row's.
    #[serde(flatten)]
    pub row: Row,
    /// Its `url` without the scheme or a trailing slash (`github.com/a/q`),
    /// linked to it; only for a web address (a site path means nothing on
    /// paper, and the HTML CV links the title there).
    pub address: Option<Link>,
}

/// Builds the document for `inputs.form`: its sections from what the
/// period keeps ([`crate::query::within`]), its header from the whole CV
/// (the headline still names current roles, then the period).
#[must_use]
pub fn document(inputs: &Inputs<'_>) -> Document {
    let kept = (!inputs.period.is_all()).then(|| crate::query::within(inputs.cv, inputs.period));
    let narrowed = Inputs {
        cv: kept.as_ref().unwrap_or(inputs.cv),
        ..*inputs
    };
    let left_out = left_out(inputs);
    let sections = order(&narrowed, &left_out)
        .iter()
        .filter_map(|section| block(&narrowed, section, &left_out))
        .collect();
    Document {
        form: inputs.form,
        style: inputs.style.clone(),
        person: person(inputs),
        sections,
    }
}

/// The sections the document leaves out: every one not named when the
/// render names some (certifications print under education, so naming
/// either keeps education, and naming education keeps certifications
/// unless `[cv]` leaves them out); else what `[cv]` leaves out.
fn left_out(inputs: &Inputs<'_>) -> Vec<Section> {
    let configured = inputs.settings.cv.left_out(inputs.cv);
    if inputs.only.is_empty() {
        return configured;
    }
    let named = |section: &Section| inputs.only.contains(section);
    let shown = |section: &Section| match section {
        Section::Education => named(section) || named(&Section::Certifications),
        Section::Certifications => {
            named(section) || (named(&Section::Education) && !configured.contains(section))
        }
        _ => named(section),
    };
    let all = Section::all(inputs.cv);
    all.into_iter().filter(|section| !shown(section)).collect()
}

/// The sections the render names that this form never shows, whatever the
/// data: the résumé keeps only employment, education and user-defined
/// sections (any one named); advising and grants are the long CV's; the
/// short CV has no certifications.
#[must_use]
pub fn unshown(inputs: &Inputs<'_>) -> Vec<Section> {
    let left_out = left_out(inputs);
    let order = order(inputs, &left_out);
    let shows = |section: &Section| match section {
        Section::Certifications => {
            inputs.form != Form::Short && order.contains(&Section::Education)
        }
        _ => order.contains(section) && built(inputs, section, &left_out).is_some(),
    };
    inputs.only.iter().filter(|s| !shows(s)).cloned().collect()
}

/// Whether the form shows user-defined `section`: its `forms` name it, or
/// the render does.
fn in_form(inputs: &Inputs<'_>, section: &CustomSection) -> bool {
    section.forms.contains(&inputs.form) || inputs.only.contains(&section.section())
}

/// Whether an entry still going counts as current: always in a period's
/// CV, which keeps only what ran in the period; else only when it has no
/// end.
fn current(inputs: &Inputs<'_>, ongoing: bool) -> bool {
    ongoing || !inputs.period.is_all()
}

/// Built-in sections in academic CV order: every built-in one but
/// certifications, which print under education (projects and news are
/// there too, and left out unless `[cv] show` names them).
fn academic_order() -> impl Iterator<Item = Section> {
    Section::built_ins().filter(|section| *section != Section::Certifications)
}

/// The sections this form shows, in order, each once, without the ones in
/// `left_out`.
fn order(inputs: &Inputs<'_>, left_out: &[Section]) -> Vec<Section> {
    let base: Vec<Section> = match inputs.form {
        Form::Resume => RESUME_ORDER.to_vec(),
        _ => configured_order(&inputs.settings.cv.order, inputs.cv),
    };
    let mut sections: Vec<Section> = Vec::new();
    for section in base {
        if !sections.contains(&section) {
            sections.push(section);
        }
    }
    let pending: Vec<&CustomSection> = inputs
        .cv
        .custom
        .iter()
        .filter(|s| in_form(inputs, s) && !sections.contains(&s.section()))
        .collect();
    place_custom(&mut sections, pending, inputs);
    sections.retain(|section| !left_out.contains(section));
    sections
}

/// `order` (user-defined sections included), then the academic sections it
/// leaves out, in their default order.
fn configured_order(order: &[String], cv: &Cv) -> Vec<Section> {
    let configured =
        Section::parse_known(order, cv).filter(|section| *section != Section::Certifications);
    configured.chain(academic_order()).collect()
}

/// Inserts each pending user-defined section after the section its `after`
/// names, in passes, so a section after another user-defined one is placed
/// whatever the file order. Sections after the same anchor keep file order.
/// Whatever has no usable anchor goes at the end (before education on the
/// résumé).
fn place_custom(
    sections: &mut Vec<Section>,
    mut pending: Vec<&CustomSection>,
    inputs: &Inputs<'_>,
) {
    let mut placed: Vec<Section> = Vec::new();
    loop {
        let before = pending.len();
        pending.retain(|section| !try_place(sections, &mut placed, section, inputs.cv));
        if pending.len() == before {
            break;
        }
    }
    for section in pending {
        let at = match inputs.form {
            Form::Resume => sections
                .iter()
                .position(|s| *s == Section::Education)
                .unwrap_or(sections.len()),
            _ => sections.len(),
        };
        sections.insert(at, section.section());
    }
}

/// Places `section` after its anchor, past sections already placed there;
/// returns whether it could.
fn try_place(
    sections: &mut Vec<Section>,
    placed: &mut Vec<Section>,
    section: &CustomSection,
    cv: &Cv,
) -> bool {
    let after = section
        .after
        .as_deref()
        .and_then(|a| Section::parse(a, cv).ok());
    let Some(anchor) = after.and_then(|a| sections.iter().position(|s| *s == a)) else {
        return false;
    };
    let mut at = anchor + 1;
    while sections.get(at).is_some_and(|s| placed.contains(s)) {
        at += 1;
    }
    sections.insert(at, section.section());
    placed.push(section.section());
    true
}

/// The header.
fn person(inputs: &Inputs<'_>) -> Person {
    let profile = &inputs.cv.profile;
    let website = profile.website.as_deref().map(shown_link);
    let orcid = profile
        .orcid
        .as_ref()
        .zip(profile.orcid_url())
        .map(|(id, url)| Link {
            label: format!("ORCID {id}"),
            url,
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

/// The lines under the name: [`roles`], then the period when the CV keeps
/// only one.
fn headline(inputs: &Inputs<'_>) -> Vec<String> {
    let mut lines = roles(inputs);
    lines.extend(inputs.period.label());
    lines
}

/// Who the person is: `headline` if set, else current roles.
fn roles(inputs: &Inputs<'_>) -> Vec<String> {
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

/// `url` without `https://` or `http://` (in any case), and without a
/// trailing slash.
fn strip_scheme(url: &str) -> String {
    let rest = after_scheme(url).unwrap_or(url);
    rest.trim_end_matches('/').to_owned()
}

/// `url` linked under its own address, as a CV prints it: no scheme, no
/// trailing slash.
fn shown_link(url: &str) -> Link {
    Link {
        label: strip_scheme(url),
        url: url.to_owned(),
    }
}

/// The block for `section`, or `None` when this form leaves it out or it
/// would be empty. Certifications print under education, never alone.
fn block(inputs: &Inputs<'_>, section: &Section, left_out: &[Section]) -> Option<Block> {
    built(inputs, section, left_out).filter(|block| !is_empty(block))
}

/// The block for `section` in this form, empty or not; `None` when the
/// form never shows it.
fn built(inputs: &Inputs<'_>, section: &Section, left_out: &[Section]) -> Option<Block> {
    match section {
        Section::Education => Some(education(inputs, left_out)),
        Section::Certifications => None,
        Section::Employment => Some(employment(inputs)),
        Section::Teaching => teaching(inputs),
        Section::Publications => publications(inputs),
        Section::Presentations => presentations(inputs),
        Section::Advising => advising(inputs),
        Section::Grants => grants(inputs),
        Section::Service => service(inputs),
        Section::Projects => projects(inputs),
        Section::News => news(inputs),
        Section::Custom(name) => inputs
            .cv
            .custom_section(name)
            .and_then(|s| custom_block(inputs, s)),
    }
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
        Block::Grants { items, .. } | Block::News { items, .. } => items.is_empty(),
        Block::Projects { items, .. } => items.is_empty(),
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
/// short CV and unless `[cv] hide` names them (they are in `left_out`),
/// certifications.
fn education(inputs: &Inputs<'_>, left_out: &[Section]) -> Block {
    let profile = &inputs.cv.profile;
    let hidden = left_out.contains(&Section::Certifications);
    let certifications = profile
        .certifications
        .iter()
        .filter(|_| inputs.form != Form::Short && !hidden);
    let certifications = certifications.map(|c| Row {
        title: c.name.clone(),
        label: Some(c.issuer.clone()),
        when: Some(c.date.to_string()),
        ..Row::default()
    });
    Block::Education {
        title: "Education".to_owned(),
        degrees: degrees(inputs),
        certifications: certifications.collect(),
    }
}

/// The degrees, newest first, with thesis details in the long CV; none
/// when the render names certifications but not education (they print
/// under education alone).
fn degrees(inputs: &Inputs<'_>) -> Vec<DegreeRow> {
    let long = inputs.form == Form::Long;
    let wanted = inputs.only.is_empty() || inputs.only.contains(&Section::Education);
    let degrees = inputs.cv.profile.education.iter().filter(|_| wanted);
    degrees
        .map(|d| DegreeRow {
            degree: d.degree.clone(),
            field: d.field.clone(),
            school: d.school.clone(),
            when: d.date.to_string(),
            details: if long { degree_details(d) } else { Vec::new() },
        })
        .collect()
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
        .filter(|p| keep(form, p.short, current(inputs, p.is_current())));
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
    Block::Employment {
        title: employment_title(inputs).to_owned(),
        positions: rows.collect(),
    }
}

/// The employment section's heading: the short CV's are its current
/// positions, or a period's.
fn employment_title(inputs: &Inputs<'_>) -> &'static str {
    match inputs.form {
        Form::Long => "Employment History",
        Form::Short if inputs.period.is_all() => "Current Positions",
        Form::Short => "Positions",
        Form::Resume => "Experience",
    }
}

/// Teaching, grouped by school in first-seen order. The template joins a
/// school's courses onto one line in the short CV.
fn teaching(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let long = inputs.form == Form::Long;
    // The introduction speaks of a whole career, so a period's CV has none.
    let intro = long && inputs.period.is_all();
    let profile = &inputs.cv.profile;
    Some(Block::Teaching {
        title: "Teaching Experience".to_owned(),
        summary: profile.teaching_summary.clone().filter(|_| intro),
        topics: profile.teaching_topics.clone().filter(|_| intro),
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
            ..Row::default()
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

/// Talks, newest first; unreviewed ones are left out, and the short CV
/// keeps recent ones.
fn presentations(inputs: &Inputs<'_>) -> Option<Block> {
    if inputs.form == Form::Resume {
        return None;
    }
    let settings = &inputs.settings.cv;
    let talks = inputs.cv.reviewed_talks().into_iter();
    let talks = talks.filter(|t| keep(inputs.form, t.short, recent(inputs, t.date.year())));
    Some(Block::Presentations {
        title: "Invited Lectures and Presentations".to_owned(),
        talks: talks.map(|t| cite::talk(t, &settings.self_names)).collect(),
        // The closing note sums up a whole career, so a period's CV has none.
        note: settings
            .talks_note
            .clone()
            .filter(|_| inputs.form == Form::Long && inputs.period.is_all()),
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
        ..Row::default()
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
    let kept = |project: &&Project| keep(inputs.form, None, current(inputs, project.is_current()));
    let items = inputs.cv.projects.iter().filter(kept).map(project_row);
    Some(Block::Projects {
        title: "Projects".to_owned(),
        items: items.collect(),
    })
}

/// `project` as a CV prints it: its row, and its address when its home is
/// a web address with something after the scheme (`https:///` has none).
fn project_row(project: &Project) -> ProjectRow {
    let address = project
        .url
        .as_deref()
        .filter(|url| is_web_address(url))
        .map(shown_link)
        .filter(|address| !address.label.is_empty());
    ProjectRow {
        row: Row {
            title: project.title.clone(),
            label: role_and_status(project),
            when: project.start.map(|start| span_label(start, project.end)),
            details: project.description.iter().cloned().collect(),
            url: project.url.clone(),
        },
        address,
    }
}

/// `project`'s role and status as a CV prints them (`lead · archive`), or
/// whichever of the two it has; a blank one counts as missing, as on the
/// website's cards.
fn role_and_status(project: &Project) -> Option<String> {
    let parts: Vec<&str> = [project.role.as_deref(), project.status.as_deref()]
        .into_iter()
        .flatten()
        .filter(|part| !part.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(ROLE_STATUS_SEPARATOR))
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
        url: Some(story.url.clone()),
        ..Row::default()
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
            .filter(|r| keep(inputs.form, r.short, current(inputs, r.is_current())))
            .map(|r| Row {
                title: r.summary(),
                label: None,
                when: Some(span_label(r.start, r.end)),
                details: if long { r.notes.clone() } else { Vec::new() },
                ..Row::default()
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
    if !in_form(inputs, section) {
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
            details: entry.details.clone(),
            url: entry.url.clone(),
            ..Row::default()
        },
        Layout::List | Layout::Dated => Row {
            title: entry.title.clone().unwrap_or_default(),
            label: entry.org.clone(),
            when,
            details: entry.details.clone(),
            url: entry.url.clone(),
        },
    }
}

#[cfg(test)]
mod tests;

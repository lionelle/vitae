//! Interactive questions for `vitae add`. What to ask comes from the entry
//! type's JSON Schema, so every section, user-defined ones included, gets
//! prompts with no code of its own. [`Terminal`] asks on stderr; the [`Ask`]
//! trait lets tests script the answers.

use serde_json::Value;

use crate::date::Date;
use crate::edit::entries::{self, GROUP};
use crate::edit::fields;
use crate::edit::fields::Fields;
use crate::edit::papers::ID;
use crate::edit::papers::KIND;
use crate::edit::{COURSE, is_semester};
use crate::error::{Error, Result};
use crate::model::bib::{PubKind, field};
use crate::model::teaching::Offering;
use crate::model::{Cv, Entry, Section};

/// How a field is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One line of text.
    Text,
    /// A date, checked as it is typed.
    Date,
    /// Yes or no.
    Flag,
    /// Lines of text, one item each, ended by an empty line.
    List,
}

/// A question for one field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The field it fills.
    pub field: String,
    /// The field's description, from the schema.
    pub help: String,
    /// Whether the entry needs it.
    pub required: bool,
    /// How it is asked.
    pub kind: Kind,
}

/// A way of asking questions: the terminal, or a script in tests.
pub trait Ask {
    /// Asks for a line of text. An empty answer skips an optional field;
    /// `check` vets an answer before it is accepted.
    ///
    /// # Errors
    ///
    /// When the question cannot be asked (no terminal, input closed).
    fn text(
        &mut self,
        prompt: &str,
        required: bool,
        check: &dyn Fn(&str) -> bool,
    ) -> Result<String>;

    /// Asks yes or no (no by default).
    ///
    /// # Errors
    ///
    /// As [`Ask::text`].
    fn confirm(&mut self, prompt: &str) -> Result<bool>;

    /// Asks to pick one of `options`, and returns its index.
    ///
    /// # Errors
    ///
    /// As [`Ask::text`].
    fn choose(&mut self, prompt: &str, options: &[String]) -> Result<usize>;

    /// Asks to pick any of `options` (all picked to begin with), and
    /// returns their indexes.
    ///
    /// # Errors
    ///
    /// As [`Ask::text`].
    fn choose_many(&mut self, prompt: &str, options: &[String]) -> Result<Vec<usize>>;
}

/// The questions for an entry whose JSON Schema is `schema`, in field
/// order. The `id` is left out, and so are fields that are not text, dates,
/// plain flags or lists of text: nested objects, and three-way flags
/// (`short`, `site`: unset, true or false), which override a default and are
/// set with `vitae edit`.
#[must_use]
pub fn questions(schema: &Value) -> Vec<Question> {
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map_or_default(|r| r.iter().filter_map(Value::as_str).collect());
    let properties = schema.get("properties").and_then(Value::as_object);
    let properties = properties.into_iter().flatten();
    properties
        .filter(|(field, _)| *field != ID)
        .filter_map(|(field, property)| {
            Some(Question {
                field: field.clone(),
                help: help(property),
                required: required.contains(&field.as_str()),
                kind: kind(property)?,
            })
        })
        .collect()
}

/// How a property is asked for, or `None` when it is not asked.
fn kind(property: &Value) -> Option<Kind> {
    let is_date = |p: &Value| p.get("$ref").and_then(Value::as_str) == Some("#/$defs/Date");
    if is_date(property) {
        return Some(Kind::Date);
    }
    if let Some(any) = property.get("anyOf").and_then(Value::as_array) {
        return any.iter().any(is_date).then_some(Kind::Date);
    }
    let types = property.get("type");
    let one = |name: &str| types == Some(&Value::from(name));
    let nullable = |name: &str| types == Some(&serde_json::json!([name, "null"]));
    let items = property.pointer("/items/type");
    if one("string") || nullable("string") {
        Some(Kind::Text)
    } else if one("boolean") {
        Some(Kind::Flag)
    } else if one("array") && items == Some(&Value::from("string")) {
        Some(Kind::List)
    } else {
        None
    }
}

/// A property's description, on one line.
fn help(property: &Value) -> String {
    let text = property.get("description").and_then(Value::as_str);
    text.unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Asks the `questions` that `fields` does not answer yet (only the
/// required ones when `required_only`), adding the answers to `fields`.
///
/// # Errors
///
/// When a question cannot be asked.
pub fn interview(
    ask: &mut dyn Ask,
    questions: &[Question],
    fields: &mut Fields,
    required_only: bool,
) -> Result<()> {
    let open = questions
        .iter()
        .filter(|q| !fields.contains_key(&q.field) && (q.required || !required_only));
    for question in open.collect::<Vec<_>>() {
        if let Some(answer) = answer(ask, question)? {
            fields.insert(question.field.clone(), answer);
        }
    }
    Ok(())
}

/// Asks one question; `None` when it was skipped.
fn answer(ask: &mut dyn Ask, question: &Question) -> Result<Option<Value>> {
    let prompt = if question.help.is_empty() {
        question.field.clone()
    } else {
        format!("{} ({})", question.field, question.help)
    };
    let required = question.required;
    let value = match question.kind {
        Kind::Text => Value::from(ask.text(&prompt, required, &|_| true)?),
        Kind::Date => Value::from(ask.text(&prompt, required, &|t| Date::parse(t).is_ok())?),
        Kind::Flag => Value::from(ask.confirm(&prompt)?),
        Kind::List => Value::from(lines(ask, &format!("{prompt}, one per line"))?),
    };
    let skipped = value == "" || value == false || value == Value::Array(Vec::new());
    Ok((!skipped).then_some(value))
}

/// Asks for lines until an empty one.
fn lines(ask: &mut dyn Ask, prompt: &str) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    loop {
        let line = ask.text(prompt, false, &|_| true)?;
        if line.trim().is_empty() {
            return Ok(lines);
        }
        lines.push(line);
    }
}

/// Asks for whatever a new entry in `section` still needs: a course for a
/// `semester`, a group for a service role, then the entry's fields (only
/// the required ones when `required_only`).
///
/// # Errors
///
/// When the section is unknown or a question cannot be asked.
pub fn ask_entry(
    ask: &mut dyn Ask,
    cv: &Cv,
    section: &str,
    fields: &mut Fields,
    required_only: bool,
) -> Result<()> {
    let schema = if is_semester(section) {
        pick_course(ask, cv, fields)?;
        fields::schema::<Offering>()
    } else {
        let section = Section::parse(section, cv)?;
        if section == Section::Publications {
            return interview(ask, &paper_questions(), fields, required_only);
        }
        if section == Section::Service {
            pick_group(ask, cv, fields)?;
        }
        entries::schema(&section)?
    };
    interview(ask, &questions(&schema), fields, required_only)
}

/// The BibTeX fields a new publication is asked for after its kind: name,
/// help, whether it is required, and how it is asked.
const PAPER_FIELDS: [(&str, &str, bool, Kind); 9] = [
    ("title", "The title", true, Kind::Text),
    (
        "author",
        "Family, Given and Family, Given",
        true,
        Kind::Text,
    ),
    ("date", "When it was published", true, Kind::Date),
    ("booktitle", "The proceedings or book", false, Kind::Text),
    ("journal", "The journal", false, Kind::Text),
    (
        field::VENUESHORT,
        "The venue's short name (SIGCSE 2026)",
        false,
        Kind::Text,
    ),
    ("pages", "The page range", false, Kind::Text),
    (field::DOI, "The DOI", false, Kind::Text),
    (field::AWARD, "An award (Best Paper)", false, Kind::Text),
];

/// The questions for a new publication: its kind, then [`PAPER_FIELDS`].
fn paper_questions() -> Vec<Question> {
    let kind = Question {
        field: KIND.into(),
        help: PubKind::names(),
        required: true,
        kind: Kind::Text,
    };
    let fields = PAPER_FIELDS
        .iter()
        .map(|&(field, help, required, kind)| Question {
            field: field.into(),
            help: help.into(),
            required,
            kind,
        });
    std::iter::once(kind).chain(fields).collect()
}

/// Asks for the fields a paper fetched by DOI does not bring: its venue's
/// short name and an award.
///
/// # Errors
///
/// When a question cannot be asked.
pub fn ask_paper_extras(ask: &mut dyn Ask, fields: &mut Fields) -> Result<()> {
    let extras = paper_questions().into_iter();
    let extras: Vec<Question> = extras
        .filter(|q| [field::VENUESHORT, field::AWARD].contains(&q.field.as_str()))
        .collect();
    interview(ask, &extras, fields, false)
}

/// Asks which course a semester is for, unless `fields` names one.
fn pick_course(ask: &mut dyn Ask, cv: &Cv, fields: &mut Fields) -> Result<()> {
    if fields.contains_key(COURSE) || cv.teaching.is_empty() {
        return Ok(());
    }
    let options: Vec<String> = cv.teaching.iter().map(Entry::summary).collect();
    let picked = ask.choose("Which course", &options)?;
    if let Some(course) = cv.teaching.get(picked) {
        fields.insert(COURSE.into(), Value::from(course.id.clone()));
    }
    Ok(())
}

/// Asks which group a service role belongs to, unless `fields` names one:
/// one of the groups there are, or a new one.
fn pick_group(ask: &mut dyn Ask, cv: &Cv, fields: &mut Fields) -> Result<()> {
    if fields.contains_key(GROUP) {
        return Ok(());
    }
    let mut options: Vec<String> = cv.service.iter().map(|g| g.group.clone()).collect();
    options.push("A new group".into());
    let picked = ask.choose("Where (the group)", &options)?;
    let group = match cv.service.get(picked) {
        Some(group) => group.group.clone(),
        None => ask.text("The new group's name", true, &|_| true)?,
    };
    fields.insert(GROUP.into(), Value::from(group));
    Ok(())
}

/// Asks on the terminal, through stderr.
#[derive(Clone, Copy, Debug, Default)]
pub struct Terminal;

/// An [`Error`] for a question that could not be asked.
fn not_asked(err: &dialoguer::Error) -> Error {
    Error::Usage(format!("could not ask: {err}"))
}

impl Ask for Terminal {
    fn text(
        &mut self,
        prompt: &str,
        required: bool,
        check: &dyn Fn(&str) -> bool,
    ) -> Result<String> {
        dialoguer::Input::<String>::new()
            .with_prompt(prompt)
            .allow_empty(!required)
            .validate_with(|text: &String| -> Result<(), &str> {
                let empty = text.trim().is_empty();
                if (empty && !required) || (!empty && check(text)) {
                    Ok(())
                } else {
                    Err("that does not fit; try again")
                }
            })
            .interact_text()
            .map_err(|err| not_asked(&err))
    }

    fn confirm(&mut self, prompt: &str) -> Result<bool> {
        let confirm = dialoguer::Confirm::new().with_prompt(prompt).default(false);
        confirm.interact().map_err(|err| not_asked(&err))
    }

    fn choose(&mut self, prompt: &str, options: &[String]) -> Result<usize> {
        let select = dialoguer::Select::new().with_prompt(prompt).items(options);
        select.default(0).interact().map_err(|err| not_asked(&err))
    }

    fn choose_many(&mut self, prompt: &str, options: &[String]) -> Result<Vec<usize>> {
        let picked = vec![true; options.len()];
        let select = dialoguer::MultiSelect::new()
            .with_prompt(prompt)
            .items(options);
        select
            .defaults(&picked)
            .interact()
            .map_err(|err| not_asked(&err))
    }
}

/// Scripted answers, for tests.
#[cfg(test)]
pub(crate) mod script {
    use std::collections::VecDeque;

    use super::Ask;
    use crate::error::{Error, Result};

    /// Answers questions from a script, and records the prompts it was shown.
    #[derive(Default)]
    pub(crate) struct Script {
        /// The answers, in order: text, `yes`/`no`, an option's index, or
        /// indexes separated by commas (none for an empty answer).
        answers: VecDeque<&'static str>,
        /// Every prompt shown.
        pub(crate) asked: Vec<String>,
    }

    impl Script {
        /// A script giving `answers` in order.
        pub(crate) fn new(answers: &[&'static str]) -> Self {
            Self {
                answers: answers.iter().copied().collect(),
                asked: Vec::new(),
            }
        }

        /// The next answer, recording `prompt`.
        fn next(&mut self, prompt: &str) -> Result<&'static str> {
            self.asked.push(prompt.to_owned());
            self.answers
                .pop_front()
                .ok_or_else(|| Error::Usage(format!("no answer for {prompt}")))
        }
    }

    impl Ask for Script {
        fn text(&mut self, prompt: &str, _: bool, check: &dyn Fn(&str) -> bool) -> Result<String> {
            loop {
                let answer = self.next(prompt)?;
                if answer.is_empty() || check(answer) {
                    return Ok(answer.to_owned());
                }
            }
        }

        fn confirm(&mut self, prompt: &str) -> Result<bool> {
            Ok(self.next(prompt)? == "yes")
        }

        fn choose(&mut self, prompt: &str, _: &[String]) -> Result<usize> {
            Ok(self.next(prompt)?.parse().unwrap())
        }

        fn choose_many(&mut self, prompt: &str, _: &[String]) -> Result<Vec<usize>> {
            let answer = self.next(prompt)?;
            let picked = answer.split(',').filter(|i| !i.is_empty());
            Ok(picked.map(|i| i.parse().unwrap()).collect())
        }
    }
}

#[cfg(test)]
mod tests;

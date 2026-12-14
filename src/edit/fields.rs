//! Changes to an entry's fields by name. They are applied to the entry's
//! JSON form and read back through its own deserializer, so one code path
//! edits every section, and a bad value fails the way it would in the file.

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// An entry's fields by name, as JSON.
pub type Fields = Map<String, Value>;

/// One change to a field.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// Sets the field to the value; `null` removes it.
    Set(String, Value),
    /// Removes the field.
    Unset(String),
    /// Appends the value (or each item of a list) to a list field.
    Push(String, Value),
}

impl Op {
    /// The field it changes.
    #[must_use]
    pub fn field(&self) -> &str {
        match self {
            Self::Set(field, _) | Self::Unset(field) | Self::Push(field, _) => field,
        }
    }

    /// The changes a JSON object describes, as MCP tools pass them: each
    /// value sets its field, and `null` removes it.
    #[must_use]
    pub fn from_fields(fields: Fields) -> Vec<Self> {
        fields
            .into_iter()
            .map(|(field, value)| Self::Set(field, value))
            .collect()
    }
}

/// Reads a value typed on the command line. `true` and `false` are flags;
/// text starting with `[`, `{` or a quote is YAML (`[a, b]` is a list,
/// `"true"` is text); anything else is text as typed, so `2024` stays text
/// until a date field reads it.
///
/// # Errors
///
/// When text that starts like YAML is not valid YAML.
pub fn parse_value(text: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    match trimmed {
        "true" => Ok(Value::Bool(true)),
        "false" => Ok(Value::Bool(false)),
        _ if trimmed.starts_with(['[', '{', '"', '\'']) => {
            serde_norway::from_str(trimmed).map_err(|err| format!("`{trimmed}`: {err}"))
        }
        _ => Ok(Value::String(text.to_owned())),
    }
}

/// Reads `field=value`, as `--set` and `--push` take it.
///
/// # Errors
///
/// When there is no `=`, the field name is empty, or the value is bad YAML.
pub fn parse_assignment(text: &str) -> Result<(String, Value), String> {
    let (field, value) = split_pair(text)?;
    Ok((field.to_owned(), parse_value(value)?))
}

/// `name=value` split at its first `=`: the name trimmed and not empty, the
/// value as it is (a YAML value keeps its spaces).
///
/// # Errors
///
/// When there is no `=`, or nothing names the value.
pub fn split_pair(text: &str) -> Result<(&str, &str), String> {
    match text.split_once('=') {
        Some((name, value)) if !name.trim().is_empty() => Ok((name.trim(), value)),
        _ => Err(format!("`{text}` is not NAME=VALUE")),
    }
}

/// The fields entries of type `E` have, in the order they are written.
#[must_use]
pub fn names<E: JsonSchema>() -> Vec<String> {
    property_names(&schema::<E>())
}

/// The JSON Schema of `E`.
#[must_use]
pub fn schema<E: JsonSchema>() -> Value {
    schemars::schema_for!(E).to_value()
}

/// The property names of an object's JSON Schema, in order.
#[must_use]
pub fn property_names(schema: &Value) -> Vec<String> {
    let properties = schema.get("properties").and_then(Value::as_object);
    properties.map_or_default(|p| p.keys().cloned().collect())
}

/// A new `E` from `fields`.
///
/// # Errors
///
/// When a field is unknown, a required one is missing, or a value does not
/// fit its field.
pub fn build<E: DeserializeOwned + JsonSchema>(fields: &Fields) -> Result<E, String> {
    check_names::<E>(fields.keys().map(String::as_str))?;
    serde_json::from_value(Value::Object(fields.clone())).map_err(|err| err.to_string())
}

/// `entry` with `ops` applied.
///
/// # Errors
///
/// When a field is unknown, a pushed-to field is not a list, a required
/// field was removed, or a value does not fit its field.
pub fn apply<E>(entry: &E, ops: &[Op]) -> Result<E, String>
where
    E: Serialize + DeserializeOwned + JsonSchema,
{
    check_names::<E>(ops.iter().map(Op::field))?;
    let value = serde_json::to_value(entry).map_err(|err| err.to_string())?;
    let Value::Object(mut fields) = value else {
        return Err("entries are not objects".into());
    };
    for op in ops {
        apply_op(&mut fields, op)?;
    }
    serde_json::from_value(Value::Object(fields)).map_err(|err| err.to_string())
}

/// Applies one change to `fields`.
fn apply_op(fields: &mut Fields, op: &Op) -> Result<(), String> {
    match op {
        Op::Set(field, Value::Null) | Op::Unset(field) => {
            fields.remove(field);
        }
        Op::Set(field, value) => {
            fields.insert(field.clone(), value.clone());
        }
        Op::Push(field, value) => {
            let list = fields
                .entry(field.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            let Value::Array(items) = list else {
                return Err(format!("`{field}` is not a list"));
            };
            match value {
                Value::Array(more) => items.extend(more.iter().cloned()),
                one => items.push(one.clone()),
            }
        }
    }
    Ok(())
}

/// Fails naming the first of `fields` that `E` does not have, and listing
/// the ones it does.
fn check_names<'a, E: JsonSchema>(fields: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let known = names::<E>();
    match fields.into_iter().find(|f| !known.iter().any(|k| k == f)) {
        Some(field) => Err(format!(
            "no field `{field}`; fields are: {}",
            known.join(", ")
        )),
        None => Ok(()),
    }
}

/// `value`, a JSON object, as fields.
#[cfg(test)]
pub(crate) fn object(value: Value) -> Fields {
    serde_json::from_value(value).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    use crate::model::presentations::Talk;
    use serde_json::json;

    /// A talk with every required field.
    fn talk() -> Talk {
        build(&object(json!({
            "type": "Keynote", "title": "On Tests", "event": "Conf", "date": "2024-03"
        })))
        .unwrap()
    }

    #[test]
    fn test_parse_value_kinds() {
        let cases = [
            ("true", json!(true)),
            ("false", json!(false)),
            ("2024", json!("2024")),
            (" Fall 2024", json!(" Fall 2024")),
            ("[a, b]", json!(["a", "b"])),
            ("{term: Fall 2024}", json!({"term": "Fall 2024"})),
            ("\"true\"", json!("true")),
            ("'x: y'", json!("x: y")),
            ("", json!("")),
        ];
        for (text, expected) in cases {
            assert_eq!(parse_value(text).unwrap(), expected, "{text}");
        }
        assert!(parse_value("[a, b").is_err());
    }

    #[test]
    fn test_split_pair_keeps_the_value_and_needs_a_name() {
        assert_eq!(split_pair(" title = a = b"), Ok(("title", " a = b")));
        assert_eq!(split_pair("x="), Ok(("x", "")));
        for bad in ["title", "=1", "  =1"] {
            let err = split_pair(bad).unwrap_err();
            assert!(err.contains("is not NAME=VALUE"), "{bad}: {err}");
        }
    }

    #[test]
    fn test_parse_assignment_splits_on_first_equals() {
        let (field, value) = parse_assignment("title=a=b").unwrap();
        assert_eq!((field.as_str(), value), ("title", json!("a=b")));
        assert_eq!(parse_assignment(" short =true").unwrap().0, "short");
        for bad in ["title", "=x", " =x"] {
            assert!(parse_assignment(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn test_names_follow_struct_order() {
        let names = names::<Talk>();
        assert_eq!(names[..4], ["id", "type", "speakers", "title"]);
    }

    #[test]
    fn test_build_reports_missing_and_unknown_fields() {
        let missing = build::<Talk>(&object(json!({"title": "x"}))).unwrap_err();
        assert!(missing.contains("missing field `type`"), "{missing}");
        let unknown = build::<Talk>(&object(json!({"titel": "x"}))).unwrap_err();
        assert!(unknown.starts_with("no field `titel`; fields are: id, type,"));
        let bad_date = object(json!({"type": "K", "title": "T", "event": "E", "date": "Fal 2024"}));
        assert!(build::<Talk>(&bad_date).is_err());
    }

    #[test]
    fn test_apply_set_unset_and_null() {
        let with_when = apply(&talk(), &[Op::Set("when".into(), json!("March 3"))]).unwrap();
        assert_eq!(with_when.when.as_deref(), Some("March 3"));
        for removal in [
            Op::Unset("when".into()),
            Op::Set("when".into(), Value::Null),
        ] {
            let removed = apply(&with_when, &[removal]).unwrap();
            assert_eq!(removed.when, None);
        }
        let dated = apply(&talk(), &[Op::Set("date".into(), json!("2025"))]).unwrap();
        assert_eq!(dated.date, Date::Year(2025));
    }

    #[test]
    fn test_apply_refuses_bad_changes() {
        let cases = [
            (Op::Unset("title".into()), "missing field `title`"),
            (Op::Set("quoted".into(), json!("yes")), "expected a boolean"),
            (Op::Set("nope".into(), json!(1)), "no field `nope`"),
            (
                Op::Push("title".into(), json!("x")),
                "`title` is not a list",
            ),
        ];
        for (op, expected) in cases {
            let err = apply(&talk(), &[op]).unwrap_err();
            assert!(err.contains(expected), "{err}");
        }
    }

    #[test]
    fn test_apply_push_one_or_many() {
        use crate::model::employment::Position;
        let position: Position = build(&object(
            json!({"title": "Dev", "org": "Acme", "start": 2020}),
        ))
        .unwrap();
        let one = apply(&position, &[Op::Push("bullets".into(), json!("a"))]).unwrap();
        let more = apply(&one, &[Op::Push("bullets".into(), json!(["b", "c"]))]).unwrap();
        assert_eq!(more.bullets, ["a", "b", "c"]);
    }

    #[test]
    fn test_apply_refuses_entries_that_are_not_objects() {
        let err = apply(&"text".to_owned(), &[]).unwrap_err();
        assert_eq!(err, "entries are not objects");
    }

    #[test]
    fn test_op_from_fields_and_field() {
        let ops = Op::from_fields(object(json!({"title": "x", "when": null})));
        assert_eq!(ops[0], Op::Set("title".into(), json!("x")));
        assert_eq!(ops[1].field(), "when");
        assert_eq!(Op::Unset("a".into()).field(), "a");
        assert_eq!(Op::Push("b".into(), json!(1)).field(), "b");
    }
}

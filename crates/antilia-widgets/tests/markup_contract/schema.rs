//! The JSON schemas of the contracts (#455), as `rows.schema.json` of the data table: a checker of the keywords they
//! use, the same subset as the TypeScript runner of `@antilia/rendered` knows, which refuses any other.

#![allow(dead_code)]

use serde_json::{Map, Value};

/// The keywords the checker knows.
pub const SUPPORTED: [&str; 15] = [
    "$schema",
    "title",
    "$defs",
    "$ref",
    "type",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "maxItems",
    "minimum",
    "maximum",
    "minLength",
    "maxLength",
    "enum",
];

/// The vendored schema `name` of `widget`, as `rows.schema.json`.
pub fn schema(widget: &str, name: &str) -> Value {
    serde_json::from_str(&super::fixture(widget, name)).unwrap_or_else(|error| panic!("{widget}/{name}: {error}"))
}

/// The vendored JSON fixture at `path` of `widget`'s folder, as `rows/answer-page.json`.
pub fn json(widget: &str, path: &str) -> Value {
    serde_json::from_str(&super::fixture(widget, path)).unwrap_or_else(|error| panic!("{widget}/{path}: {error}"))
}

/// The keywords of `schema` the checker does not know, by their JSON pointers, `#/$defs/row/pattern`.
pub fn unsupported(schema: &Value) -> Vec<String> {
    let mut found = Vec::new();
    unsupported_at(schema, "#", &mut found);
    found
}

fn unsupported_at(schema: &Value, at: &str, found: &mut Vec<String>) {
    let Some(object) = schema.as_object() else {
        return;
    };
    for (keyword, value) in object {
        let here = format!("{at}/{keyword}");
        if !SUPPORTED.contains(&keyword.as_str()) {
            found.push(here);
        } else if matches!(keyword.as_str(), "$defs" | "properties") {
            for (name, each) in value.as_object().into_iter().flatten() {
                unsupported_at(each, &format!("{here}/{name}"), found);
            }
        } else if matches!(keyword.as_str(), "items" | "additionalProperties") && value.is_object() {
            unsupported_at(value, &here, found);
        }
    }
}

/// What in `value` breaks the definition `definition` of `root`, `"answer"` for `#/$defs/answer`: none when it keeps
/// it.
pub fn check(root: &Value, definition: &str, value: &Value) -> Vec<String> {
    match root.pointer(&format!("/$defs/{definition}")) {
        Some(schema) => check_at(root, schema, value, "$"),
        None => vec![format!("the schema has no $defs/{definition}")],
    }
}

fn check_at(root: &Value, schema: &Value, value: &Value, at: &str) -> Vec<String> {
    let bad = unsupported(schema);
    if !bad.is_empty() {
        return bad
            .into_iter()
            .map(|keyword| format!("{at}: the schema has {keyword}, which the checker does not know"))
            .collect();
    }
    let Some(schema) = schema.as_object() else {
        return vec![format!("{at}: the schema is no object")];
    };
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let pointer = reference.strip_prefix('#').unwrap_or(reference);
        return match root.pointer(pointer) {
            Some(found) => check_at(root, found, value, at),
            None => vec![format!("{at}: no {reference}")],
        };
    }
    if let Some(types) = schema.get("type") {
        let types: Vec<&str> = match types {
            Value::Array(each) => each.iter().filter_map(Value::as_str).collect(),
            other => other.as_str().into_iter().collect(),
        };
        if !types_of(value).iter().any(|kind| types.contains(kind)) {
            return vec![format!("{at}: {value} is no {}", types.join(" or "))];
        }
    }
    let mut problems = Vec::new();
    if let Some(Value::Array(allowed)) = schema.get("enum")
        && !allowed.contains(value)
    {
        problems.push(format!("{at}: {value} is not one of {}", Value::Array(allowed.clone())));
    }
    match value {
        Value::Number(number) => numbers(schema, number.as_f64().unwrap_or(f64::NAN), at, &mut problems),
        Value::String(text) => lengths(schema, text.chars().count(), at, &mut problems),
        Value::Array(items) => {
            if let Some(most) = schema.get("maxItems").and_then(Value::as_u64)
                && u64::try_from(items.len()).unwrap_or(u64::MAX) > most
            {
                problems.push(format!("{at}: more than {most} items"));
            }
            if let Some(each) = schema.get("items").filter(|each| each.is_object()) {
                for (index, item) in items.iter().enumerate() {
                    problems.extend(check_at(root, each, item, &format!("{at}[{index}]")));
                }
            }
        }
        Value::Object(object) => properties(root, schema, object, at, &mut problems),
        Value::Null | Value::Bool(_) => {}
    }
    problems
}

/// The types of the schema `value` is of: an integer is a number too.
fn types_of(value: &Value) -> Vec<&'static str> {
    match value {
        Value::Null => vec!["null"],
        Value::Bool(_) => vec!["boolean"],
        Value::Number(number) if number.is_i64() || number.is_u64() => vec!["integer", "number"],
        Value::Number(number) if number.as_f64().is_some_and(|each| each.fract() == 0.0) => {
            vec!["integer", "number"]
        }
        Value::Number(_) => vec!["number"],
        Value::String(_) => vec!["string"],
        Value::Array(_) => vec!["array"],
        Value::Object(_) => vec!["object"],
    }
}

fn numbers(schema: &Map<String, Value>, number: f64, at: &str, problems: &mut Vec<String>) {
    if let Some(least) = schema.get("minimum").and_then(Value::as_f64)
        && number < least
    {
        problems.push(format!("{at}: {number} is less than {least}"));
    }
    if let Some(most) = schema.get("maximum").and_then(Value::as_f64)
        && number > most
    {
        problems.push(format!("{at}: {number} is more than {most}"));
    }
}

fn lengths(schema: &Map<String, Value>, length: usize, at: &str, problems: &mut Vec<String>) {
    let length = u64::try_from(length).unwrap_or(u64::MAX);
    if let Some(least) = schema.get("minLength").and_then(Value::as_u64)
        && length < least
    {
        problems.push(format!("{at}: shorter than {least}"));
    }
    if let Some(most) = schema.get("maxLength").and_then(Value::as_u64)
        && length > most
    {
        problems.push(format!("{at}: longer than {most}"));
    }
}

fn properties(
    root: &Value,
    schema: &Map<String, Value>,
    object: &Map<String, Value>,
    at: &str,
    problems: &mut Vec<String>,
) {
    for name in schema.get("required").and_then(Value::as_array).into_iter().flatten() {
        if let Some(name) = name.as_str()
            && !object.contains_key(name)
        {
            problems.push(format!("{at}: no {name}"));
        }
    }
    let named = schema.get("properties").and_then(Value::as_object);
    for (name, each) in object {
        let here = format!("{at}.{name}");
        match (
            named.and_then(|named| named.get(name)),
            schema.get("additionalProperties"),
        ) {
            (Some(property), _) => problems.extend(check_at(root, property, each, &here)),
            (None, Some(Value::Bool(false))) => problems.push(format!("{at}: {name}, which the schema does not name")),
            (None, Some(other)) if other.is_object() => problems.extend(check_at(root, other, each, &here)),
            (None, _) => {}
        }
    }
}

//! A render cut into literal text and variable values, so a preview can mark the values.

use kira_wire::llmprompts::Part;
use serde_json::Value as Json;

use crate::registry::Entry;
use crate::template::{self, Failure, Set};
use crate::vars::Shape;

// Private-use noncharacters that frame a wrapped value: name, value, end.
const NAME: char = '\u{fdd0}';
const VALUE: char = '\u{fdd1}';
const END: char = '\u{fdd2}';

/// Renders `entry` for `vars` with every string value marked.
pub(crate) fn parts_of(
    entry: &Entry,
    texts: &dyn Fn(&str) -> String,
    vars: &Json,
) -> Result<Vec<Part>, (Option<Box<Set>>, Failure)> {
    if entry.is_literal() {
        return Ok(literal(texts(entry.id)));
    }
    let set = Set::parse(entry.id, texts).map_err(|failure| (None, failure))?;
    let plain = match set.run(&template::data(entry.vars, vars)) {
        Ok(plain) => plain,
        Err(error) => return Err((Some(Box::new(set)), error.into())),
    };
    let wrapped = wrap(Shape::Record(entry.vars), vars, "");
    let parts = set
        .run(&template::data(entry.vars, &wrapped))
        .ok()
        .and_then(|marked| split(&marked))
        // With its frames removed, the marked render must read as the plain one.
        .filter(|(_, unmarked)| *unmarked == plain)
        .map(|(parts, _)| parts);
    Ok(parts.unwrap_or_else(|| literal(plain)))
}

/// Renders `entry` strictly, with `texts` for it and what it includes.
pub fn render_parts(
    entry: &Entry,
    texts: &dyn Fn(&str) -> String,
    vars: &Json,
) -> Result<Vec<Part>, kira_wire::llmprompts::Problem> {
    parts_of(entry, texts, vars)
        .map_err(|(set, failure)| crate::check::failure(entry, set.as_deref(), &failure))
}

fn literal(text: String) -> Vec<Part> {
    if text.is_empty() {
        return Vec::new();
    }
    vec![Part {
        text,
        ..Part::default()
    }]
}

/// A copy of `json` with each non-empty string framed by markers, named by its field path.
fn wrap(shape: Shape, json: &Json, path: &str) -> Json {
    match shape {
        Shape::Str => {
            let text: String = json
                .as_str()
                .unwrap_or_default()
                .chars()
                .filter(|c| ![NAME, VALUE, END].contains(c))
                .collect();
            if text.is_empty() {
                Json::String(text)
            } else {
                Json::String(format!("{NAME}{path}{VALUE}{text}{END}"))
            }
        }
        Shape::List(of) => json.as_array().map_or_else(
            || json.clone(),
            |list| list.iter().map(|item| wrap(*of, item, path)).collect(),
        ),
        Shape::Record(record) => record
            .fields
            .iter()
            .map(|field| {
                let path = if path.is_empty() {
                    field.name.to_owned()
                } else {
                    format!("{path}.{}", field.name)
                };
                let item = json.get(field.json).unwrap_or(&Json::Null);
                (field.json.to_owned(), wrap(field.shape, item, &path))
            })
            .collect::<serde_json::Map<_, _>>()
            .into(),
        Shape::Bool | Shape::Int => json.clone(),
    }
}

/// Turns a marked render into parts and the text without its frames; `None` when a frame is
/// broken.
fn split(mut text: &str) -> Option<(Vec<Part>, String)> {
    let mut parts = Vec::new();
    let mut unmarked = String::new();
    while let Some((before, rest)) = text.split_once(NAME) {
        parts.extend(literal(before.to_owned()));
        let (name, rest) = rest.split_once(VALUE)?;
        let (value, rest) = rest.split_once(END)?;
        unmarked.push_str(before);
        unmarked.push_str(value);
        parts.push(Part {
            text: String::new(),
            var: name.to_owned(),
            value: value.to_owned(),
        });
        text = rest;
    }
    unmarked.push_str(text);
    parts.extend(literal(text.to_owned()));
    Some((parts, unmarked))
}

//! The store's state as Settings read it.

use kira_agent_texts::{Entry, Shape, Snapshot, entries, hash};
use kira_messages::text::backend::LlmPromptsUnreadableBody;
use kira_wire::llmprompts::{PromptList, PromptView, VarView};
use serde_json::Value as Json;

/// Compact JSON with the fields in their declared order, escaped as Go escapes it.
fn json_text(shape: Shape, value: &Json, out: &mut String) {
    match shape {
        Shape::Record(record) => {
            out.push('{');
            for (at, field) in record.fields.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                quoted(field.json, out);
                out.push(':');
                json_text(
                    field.shape,
                    value.get(field.json).unwrap_or(&Json::Null),
                    out,
                );
            }
            out.push('}');
        }
        // An empty list is a nil slice there.
        Shape::List(of) => match value.as_array().filter(|list| !list.is_empty()) {
            Some(list) => {
                out.push('[');
                for (at, item) in list.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    json_text(*of, item, out);
                }
                out.push(']');
            }
            None => out.push_str("null"),
        },
        Shape::Str => quoted(value.as_str().unwrap_or_default(), out),
        Shape::Bool | Shape::Int => out.push_str(&value.to_string()),
    }
}

fn quoted(text: &str, out: &mut String) {
    for c in Json::from(text).to_string().chars() {
        match c {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
}

fn var_views(entry: &Entry) -> Vec<VarView> {
    let example = (entry.example)();
    entry
        .vars
        .fields
        .iter()
        .map(|field| {
            let value = example.get(field.json).unwrap_or(&Json::Null);
            let text = match field.shape {
                Shape::Str => value.as_str().unwrap_or_default().to_owned(),
                shape => {
                    let mut out = String::new();
                    json_text(shape, value, &mut out);
                    out
                }
            };
            VarView {
                name: field.name.to_owned(),
                required: field.required,
                example: text,
            }
        })
        .collect()
}

pub(crate) fn list(snapshot: &Snapshot) -> PromptList {
    let prompts = entries()
        .iter()
        .map(|entry| {
            let state = snapshot.states.get(entry.id).cloned().unwrap_or_default();
            PromptView {
                id: entry.id.to_owned(),
                kind: entry.kind.clone(),
                parent: entry.parent.to_owned(),
                field: entry.field.to_owned(),
                name: entry.name.to_owned(),
                title_key: entry.title_key.clone(),
                purpose_key: entry.purpose_key.clone(),
                used_by_key: entry.used_by_key.clone(),
                applies: entry.applies.clone(),
                vars: var_views(entry),
                fragments: entry
                    .required_fragments
                    .iter()
                    .map(|&id| id.to_owned())
                    .collect(),
                schema: String::new(),
                default_text: entry.default.to_owned(),
                hash: hash(&state.text),
                text: state.text,
                overridden: state.overridden,
                invalid: state.invalid,
                default_changed: state.default_changed,
                updated_at: state.updated_at,
            }
        })
        .collect();
    let store_error = if snapshot.error.is_empty() {
        String::new()
    } else {
        LlmPromptsUnreadableBody {
            cause: &snapshot.error,
        }
        .to_string()
    };
    PromptList {
        prompts,
        store_error,
        revision: snapshot.revision,
    }
}

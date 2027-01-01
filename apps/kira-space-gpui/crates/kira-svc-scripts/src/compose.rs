//! A prompt with its variables filled in, as parts a view can mark.

use std::collections::BTreeMap;

use kira_base::script_vars::{self, BUILTIN_VARS};
use kira_wire::scripts::{Param, Part};

/// The variable and parameter names `text` uses, in order of first use.
pub fn known_vars(text: &str, params: &[Param]) -> Vec<String> {
    script_vars::vars_used(text)
        .into_iter()
        .filter(|name| BUILTIN_VARS.contains(name) || params.iter().any(|p| p.name == *name))
        .map(str::to_owned)
        .collect()
}

/// Resolves in one pass: a `{name}` with a value becomes a variable part, else stays literal. A
/// value is never expanded again.
pub fn compose(text: &str, values: &BTreeMap<String, String>) -> Vec<Part> {
    let literal = |text: &str| Part {
        text: text.to_owned(),
        ..Part::default()
    };
    let mut parts = Vec::new();
    let mut last = 0;
    for (at, name) in script_vars::places(text) {
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let Some(value) = values.get(name) else {
            continue;
        };
        if at.start > last {
            parts.push(literal(&text[last..at.start]));
        }
        parts.push(Part {
            var: name.to_owned(),
            value: value.clone(),
            ..Part::default()
        });
        last = at.end;
    }
    if last < text.len() {
        parts.push(literal(&text[last..]));
    }
    parts
}

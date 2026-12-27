//! Writes one constant per message of the web catalog, grouped in a module per top-level key.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../packages/theme/src/i18n/en.json"
);

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
];

/// The one casing rule: `deleteConfirm` becomes `delete_confirm`, upper-cased for a constant.
fn snake(segment: &str) -> String {
    let mut out = String::new();
    let mut previous: Option<char> = None;
    for c in segment.chars() {
        if c.is_ascii_uppercase()
            && previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
        {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
        previous = Some(c);
    }
    out
}

fn flatten(
    node: &serde_json::Value,
    path: &str,
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    match node {
        serde_json::Value::String(text) => out.push((path.to_owned(), text.clone())),
        serde_json::Value::Object(map) => {
            for (name, child) in map {
                let valid = name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                    && name.chars().all(|c| c.is_ascii_alphanumeric());
                if !valid {
                    return Err(format!(
                        "key segment {name:?} under {path:?} is not camelCase"
                    ));
                }
                let next = if path.is_empty() {
                    name.clone()
                } else {
                    format!("{path}.{name}")
                };
                flatten(child, &next, out)?;
            }
        }
        _ => return Err(format!("{path} is not a message")),
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={CATALOG}");
    let catalog: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(CATALOG)?)?;
    let mut messages = Vec::new();
    flatten(&catalog, "", &mut messages)?;

    let mut modules: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (key, text) in messages {
        let (top, rest) = key
            .split_once('.')
            .ok_or_else(|| format!("{key} has one segment"))?;
        let module = snake(top);
        if KEYWORDS.contains(&module.as_str()) {
            return Err(format!("{key}: module {module} is a Rust keyword").into());
        }
        let name = rest
            .split('.')
            .map(|s| snake(s).to_ascii_uppercase())
            .collect::<Vec<_>>()
            .join("_");
        if let Some(other) = names.insert(format!("{module}::{name}"), key.clone()) {
            return Err(format!("{key} and {other} both generate {module}::{name}").into());
        }
        modules.entry(module).or_default().push((name, key, text));
    }

    let mut out = String::new();
    let mut all = String::new();
    for (module, entries) in &modules {
        writeln!(out, "pub mod {module} {{\n    use crate::message::Message;")?;
        for (name, key, text) in entries {
            writeln!(
                out,
                "    pub const {name}: Message = Message::new({key:?}, {text:?});"
            )?;
            writeln!(all, "    {module}::{name},")?;
        }
        writeln!(out, "}}")?;
    }
    writeln!(
        out,
        "pub const ALL: &[crate::message::Message] = &[\n{all}];"
    )?;
    let directory = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(directory.join("messages.rs"), out)?;
    Ok(())
}

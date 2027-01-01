//! Writes one constant per message of the web catalog, grouped in a module per top-level key, and
//! one struct per `backend.*` message with placeholders, a field each.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../packages/theme/src/i18n/en.json"
);

/// Keywords a raw identifier cannot spell.
const NEVER_RAW: &[&str] = &["crate", "self", "super", "Self"];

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

/// `deleteConfirm` in a struct name: `DeleteConfirm`.
fn camel(segment: &str) -> String {
    let mut chars = segment.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + chars.as_str()
    })
}

enum Piece {
    Text(String),
    Param(String),
}

/// A `backend.*` text has no plural or linked syntax, and every brace holds a name: Go's rule.
fn pieces(text: &str) -> Result<Vec<Piece>, String> {
    if text.contains(['|', '@']) {
        return Err("plural or linked syntax".into());
    }
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let (before, brace) = rest.split_at(at);
        let end = brace
            .strip_prefix('{')
            .and_then(|tail| tail.find(['{', '}']).map(|end| (tail, end)))
            .filter(|(tail, end)| tail[*end..].starts_with('}'))
            .ok_or("unbalanced braces")?;
        let (name, after) = (&end.0[..end.1], &end.0[end.1 + 1..]);
        if !name.starts_with(|c: char| c.is_ascii_alphabetic())
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!("placeholder {name:?} is not a name"));
        }
        if !before.is_empty() {
            out.push(Piece::Text(before.to_owned()));
        }
        out.push(Piece::Param(name.to_owned()));
        rest = after;
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest.to_owned()));
    }
    Ok(out)
}

fn field(placeholder: &str) -> Result<String, String> {
    let name = snake(placeholder);
    if NEVER_RAW.contains(&name.as_str()) {
        return Err(format!("placeholder {placeholder:?} cannot be a field"));
    }
    Ok(if KEYWORDS.contains(&name.as_str()) {
        format!("r#{name}")
    } else {
        name
    })
}

/// The struct of one message: its fields are its placeholders, so a call cannot miss or invent one,
/// and `Display` replaces them in one pass.
fn text_struct(out: &mut String, name: &str, key: &str, text: &str) -> Result<(), Box<dyn Error>> {
    let pieces = pieces(text).map_err(|why| format!("{key}: {why}"))?;
    let mut fields = Vec::new();
    let mut body = String::new();
    for piece in &pieces {
        match piece {
            Piece::Text(text) => writeln!(body, "            f.write_str({text:?})?;")?,
            Piece::Param(placeholder) => {
                let field = field(placeholder).map_err(|why| format!("{key}: {why}"))?;
                writeln!(
                    body,
                    "            std::fmt::Display::fmt(self.{field}, f)?;"
                )?;
                if !fields.contains(&field) {
                    fields.push(field);
                }
            }
        }
    }
    if fields.is_empty() {
        return Ok(());
    }
    writeln!(out, "    /// `{key}`\n    pub struct {name}<'a> {{")?;
    for field in fields {
        writeln!(out, "        pub {field}: &'a dyn std::fmt::Display,")?;
    }
    writeln!(
        out,
        "    }}\n    impl std::fmt::Display for {name}<'_> {{\n        \
         fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{\n\
         {body}            Ok(())\n        }}\n    }}"
    )?;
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

    let mut texts = String::new();
    let mut structs: BTreeMap<String, String> = BTreeMap::new();
    for (_, key, text) in modules.get("backend").into_iter().flatten() {
        let name: String = key.split('.').skip(1).map(camel).collect();
        if let Some(other) = structs.insert(name.clone(), key.clone()) {
            return Err(format!("{key} and {other} both generate {name}").into());
        }
        text_struct(&mut texts, &name, key, text)?;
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
    std::fs::write(directory.join("backend_texts.rs"), texts)?;
    Ok(())
}

//! The `AGENTS.md` of a config folder, generated from the schema so it cannot drift from it.

use kira_base::json::go_text;
use std::collections::HashSet;

use serde_json::Value as Json;

use crate::MAX_FILE_BYTES;
use crate::refcheck::RefChecker;

pub const DOCS_FILE: &str = "AGENTS.md";

/// The module gives the app, title, intro and file facts; options and rules come from the schema.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocModel {
    /// "Space" or "Studio".
    pub app: String,
    pub title: String,
    /// Purpose and workflow, no option facts.
    pub intro: String,
    /// File name pattern, e.g. `<id>.yaml`.
    pub pattern: String,
    /// "YAML" or "Markdown".
    pub format: String,
    pub options: Vec<DocOption>,
    pub rules: Vec<String>,
    /// Some field takes references.
    pub refs: bool,
    /// The module reads `<name>.local.yaml` beside each file.
    pub local_overrides: bool,
    pub singleton: bool,
    /// The key naming the item, when the file name is free instead of the item id.
    pub keyed_by: String,
    /// 0 is [`MAX_FILE_BYTES`].
    pub max_bytes: usize,
    /// One `## <pattern>` block per kind, for a folder that holds several.
    pub sections: Vec<DocModel>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocOption {
    /// Dotted; `[]` for list items, `*` for any key.
    pub path: String,
    pub kind: String,
    pub required: bool,
    pub default: String,
    pub allowed: Vec<String>,
    pub range: String,
    pub description: String,
    pub reference: bool,
    pub secret: bool,
}

impl DocModel {
    /// The options of `schema` with the rules' doc lines.
    pub fn from_schema(schema: &Json, rules: Vec<String>) -> Self {
        let mut walker = Walker {
            refs: RefChecker::new(schema.clone()),
            model: Self {
                rules,
                ..Self::default()
            },
            open: HashSet::new(),
        };
        walker.walk(schema, "", false);
        walker.model
    }
}

struct Walker {
    refs: RefChecker,
    model: DocModel,
    /// `$ref`s being walked, so a recursive schema ends at its second level.
    open: HashSet<String>,
}

impl Walker {
    fn walk(&mut self, schema: &Json, path: &str, required: bool) {
        let reference = schema
            .get("$ref")
            .and_then(Json::as_str)
            .filter(|r| !r.is_empty())
            .map(str::to_owned);
        if let Some(reference) = &reference
            && !self.open.insert(reference.clone())
        {
            if !path.is_empty() {
                let name = reference.strip_prefix("#/$defs/").unwrap_or(reference);
                self.model.options.push(DocOption {
                    path: path.to_owned(),
                    kind: "object".to_owned(),
                    required,
                    description: format!("Same fields as the enclosing {name}."),
                    ..DocOption::default()
                });
            }
            return;
        }
        let schema = self.refs.follow(schema).clone();
        if !path.is_empty() {
            let option = option_of(&schema, path, required);
            self.model.refs |= option.reference || option.secret;
            self.model.options.push(option);
        }
        if let Some(properties) = schema.get("properties").and_then(Json::as_object) {
            let required: HashSet<&str> = schema
                .get("required")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .filter_map(Json::as_str)
                .collect();
            let mut names: Vec<_> = properties.iter().filter(|(_, s)| s.is_object()).collect();
            names.sort_by(|a, b| a.0.cmp(b.0));
            for (name, sub) in names {
                self.walk(sub, &join(path, name), required.contains(name.as_str()));
            }
        }
        if let Some(extra) = schema.get("additionalProperties").filter(|s| s.is_object()) {
            self.walk(extra, &join(path, "*"), false);
        }
        if let Some(items) = schema.get("items").filter(|s| s.is_object()) {
            self.walk(items, &format!("{path}[]"), false);
        }
        if let Some(reference) = reference {
            self.open.remove(&reference);
        }
    }
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

fn option_of(schema: &Json, path: &str, required: bool) -> DocOption {
    let text = |key: &str| {
        schema
            .get(key)
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let marked = |key: &str| schema.get(key).and_then(Json::as_bool).unwrap_or(false);
    DocOption {
        path: path.to_owned(),
        required,
        kind: kind_of(schema),
        description: text("description"),
        range: range_of(schema),
        default: schema.get("default").map_or_else(String::new, go_text),
        allowed: schema
            .get("enum")
            .and_then(Json::as_array)
            .map(|values| values.iter().map(go_text).collect())
            .unwrap_or_default(),
        reference: marked("x-kira-ref"),
        secret: marked("x-kira-secret"),
    }
}

fn kind_of(schema: &Json) -> String {
    match schema.get("type") {
        Some(Json::String(kind)) => kind.clone(),
        Some(Json::Array(kinds)) => kinds
            .iter()
            .map(|k| k.as_str().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" or "),
        _ if schema.get("enum").is_some() => "enum".to_owned(),
        _ => String::new(),
    }
}

fn range_of(schema: &Json) -> String {
    const BOUNDS: [&str; 6] = [
        "minimum",
        "maximum",
        "minLength",
        "maxLength",
        "minItems",
        "maxItems",
    ];
    let mut parts: Vec<String> = BOUNDS
        .iter()
        .filter_map(|key| Some(format!("{key} {}", go_text(schema.get(*key)?))))
        .collect();
    if let Some(pattern) = schema.get("pattern").and_then(Json::as_str) {
        parts.push(format!("pattern `{pattern}`"));
    }
    parts.join(", ")
}

macro_rules! put {
    ($out:expr, $($arg:tt)*) => {
        $out.push_str(&format!($($arg)*));
    };
}

fn write_options(out: &mut String, options: &[DocOption], heading: &str) {
    if options.is_empty() {
        return;
    }
    put!(out, "{heading} Options\n\n");
    for option in options {
        put!(out, "- `{}`: {}", option.path, option.kind);
        if option.required {
            out.push_str(", required");
        }
        if !option.default.is_empty() {
            put!(out, ", default `{}`", option.default);
        }
        if !option.allowed.is_empty() {
            put!(out, ", one of {}", option.allowed.join(", "));
        }
        if !option.range.is_empty() {
            put!(out, ", {}", option.range);
        }
        if option.reference {
            out.push_str(", takes references");
        }
        if option.secret {
            out.push_str(", one secret reference");
        }
        if !option.description.is_empty() {
            put!(out, ". {}", option.description);
        }
        out.push('\n');
    }
    out.push('\n');
}

fn write_rules(out: &mut String, rules: &[String], heading: &str) {
    if rules.is_empty() {
        return;
    }
    put!(out, "{heading} Rules\n\n");
    for rule in rules {
        put!(out, "- {rule}\n");
    }
    out.push('\n');
}

fn write_file(out: &mut String, model: &DocModel, heading: &str, hidden: bool) {
    let limit = match model.max_bytes {
        0 => MAX_FILE_BYTES,
        limit => limit,
    };
    put!(
        out,
        "{heading} Files\n\n- Name: `{}`, {}, at most {}.\n",
        model.pattern,
        model.format,
        size_text(limit)
    );
    if model.singleton {
        out.push_str("- A single file.\n");
    } else if model.keyed_by.is_empty() {
        out.push_str("- One item per file. The file name without its extension is the item id.\n");
    } else {
        put!(
            out,
            "- One item per file. The `{}` key names the item; the file name is free.\n",
            model.keyed_by
        );
    }
    if hidden {
        out.push_str("- Hidden files and this file are never read as config.\n");
    }
    out.push('\n');
    write_options(out, &model.options, heading);
    write_rules(out, &model.rules, heading);
    if model.refs {
        put!(out, "{heading} References\n\n");
        out.push_str(
            "- `${NAME}` reads the environment variable NAME.\n\
             - `${secret:name}` reads the app secret `name`. A file holds the reference, never the secret value.\n\
             - `$${` is a literal `${`.\n\
             - Only fields marked \"takes references\" or \"one secret reference\" are resolved. A missing variable or secret fails the use, never an empty value.\n\n",
        );
    }
}

/// The text of `AGENTS.md` for `model`.
pub fn render_agents_md(model: &DocModel) -> String {
    let mut out = format!(
        "<!-- Generated by Kira {}. Edits here are overwritten at start. -->\n\n# {}\n\n",
        model.app, model.title
    );
    if !model.intro.is_empty() {
        put!(out, "{}\n\n", model.intro.trim());
    }
    if model.sections.is_empty() {
        write_file(&mut out, model, "##", true);
    }
    for section in &model.sections {
        put!(out, "## {}\n\n", section.pattern);
        if !section.intro.is_empty() {
            put!(out, "{}\n\n", section.intro.trim());
        }
        write_file(&mut out, section, "###", false);
    }
    if !model.sections.is_empty() {
        out.push_str(
            "## Files in this folder\n\n- Hidden files and this file are never read as config.\n\n",
        );
    }
    out.push_str(
        "## How changes apply\n\n\
         - Kira watches this folder. Edit a file in any editor; the change applies within a second.\n\
         - An invalid file is not applied. Kira keeps the last good version and shows the error with its line.\n\
         - Kira saves whole files. A save built on text that changed meanwhile is refused as a conflict.\n",
    );
    if model.local_overrides {
        out.push_str(
            "- Keep per-machine values in `<name>.local.yaml` beside `<name>.yaml`, out of sync and git.\n",
        );
    }
    out
}

fn size_text(bytes: usize) -> String {
    if bytes >= 1 << 20 && bytes.is_multiple_of(1 << 20) {
        format!("{} MiB", bytes >> 20)
    } else if bytes >= 1 << 10 && bytes.is_multiple_of(1 << 10) {
        format!("{} KiB", bytes >> 10)
    } else {
        format!("{bytes} bytes")
    }
}

#[cfg(test)]
mod tests;

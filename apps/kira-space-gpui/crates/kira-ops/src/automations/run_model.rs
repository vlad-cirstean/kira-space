//! The run file's form model: the keys the form writes, where a problem shows, and the checks
//! done before the server's own.

use gpui::App;
use kira_base::script_vars::{BUILTIN_VARS, vars_used};
use kira_core::text::t;
use kira_i18n::messages::catalog::automations as msg;
use kira_studio::environments::config_form::{KeyDefault, Leaf, leaf, mapping, optional};
use kira_wire::Json;

use super::data::BUILTIN_TOOLS;

/// Every leaf the form writes; unlisted keys stay in the file.
pub(super) const LEAVES: &[Leaf] = &[
    leaf(&["name"], KeyDefault::Never),
    leaf(&["command"], KeyDefault::Never),
    leaf(&["prompt"], KeyDefault::Never),
    optional(&["collection"]),
    optional(&["color"]),
    optional(&["dir"]),
    optional(&["path"]),
    leaf(&["use_ade_dir"], KeyDefault::Never),
    leaf(&["environment"], KeyDefault::Str("off")),
    optional(&["params"]),
    leaf(&["smart", "model"], KeyDefault::Never),
    leaf(&["smart", "max_budget_usd"], KeyDefault::Never),
    leaf(&["smart", "no_cost_cap"], KeyDefault::Never),
    optional(&["smart", "timeout"]),
    leaf(&["smart", "tools"], KeyDefault::Never),
    optional(&["smart", "bash_patterns"]),
    optional(&["smart", "mcp"]),
    mapping(&["mcp"]),
    leaf(&["mcp", "enabled"], KeyDefault::Bool(false)),
    optional(&["mcp", "description"]),
    leaf(&["mcp", "run"], KeyDefault::Str("prompt")),
    leaf(&["mcp", "mode"], KeyDefault::Str("short")),
    optional(&["mcp", "timeout"]),
    mapping(&["schedule"]),
    leaf(&["schedule", "cron"], KeyDefault::Never),
    optional(&["schedule", "timezone"]),
    leaf(&["schedule", "enabled"], KeyDefault::Never),
    leaf(&["schedule", "confirm"], KeyDefault::Never),
    optional(&["schedule", "timeout"]),
    optional(&["schedule", "params"]),
];

/// The JSON pointers each section claims; other problems show above the form.
pub(super) fn pointers(section: &str) -> &'static [&'static str] {
    match section {
        "script" => &[
            "/name",
            "/kind",
            "/command",
            "/prompt",
            "/collection",
            "/color",
            "/dir",
            "/path",
            "/use_ade_dir",
            "/smart",
        ],
        "folder" => &["/dir", "/path"],
        "params" => &["/params"],
        "schedule" => &["/schedule"],
        "mcp" => &["/mcp"],
        _ => &[],
    }
}

pub(super) const DEFAULT_BUDGET: f64 = 1.0;

pub(super) fn at<'a>(root: &'a Json, path: &[&str]) -> Option<&'a Json> {
    path.iter()
        .try_fold(root, |node, key| node.as_object().and_then(|m| m.get(*key)))
}

pub(crate) fn text_at(root: &Json, path: &[&str]) -> String {
    at(root, path)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub(super) fn flag_at(root: &Json, path: &[&str]) -> bool {
    at(root, path).and_then(Json::as_bool).unwrap_or(false)
}

pub(crate) fn list_at<'a>(root: &'a Json, path: &[&str]) -> &'a [Json] {
    at(root, path)
        .and_then(Json::as_array)
        .map_or(&[], Vec::as_slice)
}

pub(crate) fn strings(values: &[Json]) -> Vec<String> {
    values
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// A value that is one string or a list of them.
pub(crate) fn one_or_many(value: Option<&Json>) -> Vec<String> {
    match value {
        Some(Json::String(one)) => vec![one.clone()],
        Some(Json::Array(many)) => strings(many),
        _ => Vec::new(),
    }
}

/// Writes `value` at `path`, making the mappings on the way; `None` removes the key.
pub(crate) fn put(root: &mut Json, path: &[&str], value: Option<Json>) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut node = root;
    for key in parents {
        if !node.is_object() {
            *node = Json::Object(Default::default());
        }
        let Some(map) = node.as_object_mut() else {
            return;
        };
        node = map
            .entry((*key).to_owned())
            .or_insert_with(|| Json::Object(Default::default()));
    }
    if !node.is_object() {
        *node = Json::Object(Default::default());
    }
    let Some(map) = node.as_object_mut() else {
        return;
    };
    match value {
        Some(value) => {
            map.insert((*last).to_owned(), value);
        }
        None => {
            map.remove(*last);
        }
    }
}

pub(super) fn is_smart(model: &Json) -> bool {
    text_at(model, &["kind"]) == "smart"
}

pub(super) fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Messages per parameter row, same index as the file's params.
pub(super) fn param_errors(model: &Json, cx: &App) -> Vec<Vec<String>> {
    let prompt = text_at(model, &["prompt"]);
    let used = if is_smart(model) {
        vars_used(&prompt)
    } else {
        Vec::new()
    };
    let rows = list_at(model, &["params"]);
    let names: Vec<String> = rows
        .iter()
        .map(|p| text_at(p, &["name"]).trim().to_owned())
        .collect();
    rows.iter()
        .zip(&names)
        .enumerate()
        .map(|(i, (p, name))| {
            let mut out = Vec::new();
            let named = [("name", name.clone().into())];
            if !valid_name(name) {
                out.push(t(cx, msg::ERROR_PARAM_NAME_ERROR, &[]));
            } else if BUILTIN_VARS.contains(&name.as_str()) {
                out.push(t(cx, msg::ERROR_PARAM_RESERVED_ERROR, &named));
            } else if names.iter().position(|n| n == name) != Some(i) {
                out.push(t(cx, msg::ERROR_PARAM_TWICE_ERROR, &named));
            }
            if text_at(p, &["type"]) != "text" && list_at(p, &["options"]).is_empty() {
                out.push(t(cx, msg::ERROR_PARAM_OPTION_ERROR, &[]));
            }
            if flag_at(p, &["secret"]) && used.contains(&name.as_str()) {
                out.push(t(cx, msg::SCRIPT_SECRET_IN_PROMPT_ERROR, &[]));
            }
            out
        })
        .collect()
}

pub(super) fn budget_error(model: &Json, cx: &App) -> Option<String> {
    let smart = at(model, &["smart"])?;
    let budget = at(smart, &["max_budget_usd"])
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    (is_smart(model) && !flag_at(smart, &["no_cost_cap"]) && budget <= 0.0)
        .then(|| t(cx, msg::ERROR_BUDGET_ERROR, &[]))
}

pub(super) fn cron_error(model: &Json, cx: &App) -> Option<String> {
    (at(model, &["schedule"]).is_some() && text_at(model, &["schedule", "cron"]).trim().is_empty())
        .then(|| t(cx, msg::ERROR_REPEAT_REQUIRED_ERROR, &[]))
}

/// The `--allowedTools` words the smart settings grant.
pub(super) fn allowed_tools(model: &Json) -> Vec<String> {
    let tools = strings(list_at(model, &["smart", "tools"]));
    let patterns = strings(list_at(model, &["smart", "bash_patterns"]));
    let mut out = Vec::new();
    for tool in BUILTIN_TOOLS
        .iter()
        .filter(|t| tools.iter().any(|x| x == *t))
    {
        if *tool == "Bash" && !patterns.is_empty() {
            out.extend(patterns.iter().map(|p| format!("Bash({p})")));
        } else {
            out.push((*tool).to_owned());
        }
    }
    for choice in list_at(model, &["smart", "mcp"]) {
        let server = text_at(choice, &["server"]);
        if flag_at(choice, &["all_tools"]) {
            out.push(format!("mcp__{server}"));
        } else {
            out.extend(
                strings(list_at(choice, &["tools"]))
                    .iter()
                    .map(|tool| format!("mcp__{server}__{tool}")),
            );
        }
    }
    out
}

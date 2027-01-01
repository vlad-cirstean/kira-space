//! The run file's JSON schema, and the rules it cannot say.

use std::sync::Arc;

use kira_base::palette;
use kira_config::{Locator, Problem, Rule};
use kira_messages::messages::catalog::backend as catalog;
use kira_svc_agents::provider::Catalog;
use serde_json::{Map, Value as Json, json};

use crate::file::File;
use crate::model::{KIND_SMART, MAX_COLLECTION_RUNES, ScriptError};
use crate::{check, mcp, params, smart};

const BASE: &[u8] = include_bytes!("run.schema.json");

const KIND_RULE: &str = "kind script needs command and has no prompt and no smart. kind smart needs prompt and has no command. name is not empty.";

/// Per documented rule, the message keys it can raise without their `backend.core.runs.` head and
/// `.body` tail; a trailing `*` matches the rest. Every rule so has a doc and a check.
const OWNERS: [(&str, &[&str]); 9] = [
    (
        "A param name is unique and is not a built-in variable (task, jira, repo, branch, base, worktree).",
        &[
            "paramsMax",
            "paramName",
            "paramReserved",
            "paramDuplicate",
            "paramType",
        ],
    ),
    (
        "A text param has no options and at most one default. A secret param has no default.",
        &[
            "paramTextOptions",
            "paramTextDefault",
            "paramSecretDefault",
            "textTooLong",
            "textControl",
        ],
    ),
    (
        "A select or multiselect param has options, a default only among them, and a select has at most one default. Only a text param can be secret.",
        &[
            "paramChoiceSecret",
            "paramOptionsCount",
            "paramOptionInvalid",
            "paramOptionDuplicate",
            "paramSelectDefault",
            "paramDefaultNotOption",
        ],
    ),
    (
        "A secret param never appears in the prompt.",
        &["paramSecretInPrompt"],
    ),
    (
        "environment is off, active or the id of an environment (its file name without .environment.yaml).",
        &["environmentInvalid"],
    ),
    (
        "dir fixed needs an absolute path. dir kira has no path.",
        &["dirKiraPath", "dirFixedPath", "dirInvalid"],
    ),
    (
        "A smart run keeps its budget between 0.05 and 25 USD unless no_cost_cap is on, its timeout between 1m and 2h, and bash_patterns only with the Bash tool. MCP servers are unique and each lists tools or sets all_tools.",
        &["smart*"],
    ),
    (
        "A schedule has a valid 5-field cron and a known timezone. A script's timeout is between 1m and 24h and a smart run has none. params name non-secret params with values they accept.",
        &["cron*", "timezone*", "schedule*"],
    ),
    (
        "mcp.run is prompt or allow. mcp.description is at most 1000 characters. mcp.mode is short or long. mcp.timeout is between 1m and 24h, default 30m, 24h for mode long. A smart run cannot set mcp.enabled.",
        &["mcp*"],
    ),
];

fn owns(names: &[&str], key: &str) -> bool {
    let Some(key) = key.strip_prefix("backend.core.runs.") else {
        return false;
    };
    names.iter().any(|name| match name.strip_suffix('*') {
        Some(head) => key.starts_with(head),
        None => key.strip_suffix(".body") == Some(name),
    })
}

/// The base schema with the checks' enums and bounds written into it, so it cannot drift.
/// `space_keys` false drops `use_ade_dir`.
pub(crate) fn assemble(models: &Catalog, space_keys: bool) -> serde_json::Result<Vec<u8>> {
    let mut root: Json = serde_json::from_slice(BASE)?;
    if !space_keys && let Some(props) = root.get_mut("properties").and_then(Json::as_object_mut) {
        props.remove("use_ade_dir");
    }
    let mut set = |path: &str, key: &str, value: Json| {
        if let Some(at) = root.pointer_mut(path).and_then(Json::as_object_mut) {
            insert(at, key, value);
        }
    };
    set("/properties/color", "enum", json!(palette::names()));
    set(
        "/properties/collection",
        "maxLength",
        json!(MAX_COLLECTION_RUNES),
    );
    set("/properties/prompt", "maxLength", json!(smart::MAX_PROMPT));
    set("/properties/params", "maxItems", json!(params::MAX_PARAMS));
    let param = "/properties/params/items/properties";
    set(
        &format!("{param}/options"),
        "maxItems",
        json!(params::MAX_OPTIONS),
    );
    set(
        &format!("{param}/options/items"),
        "maxLength",
        json!(params::MAX_OPTION_RUNES),
    );
    let run = "/properties/smart/properties";
    set(&format!("{run}/model"), "enum", json!(models.aliases));
    set(
        &format!("{run}/max_budget_usd"),
        "maximum",
        json!(smart::MAX_BUDGET_USD),
    );
    set(
        &format!("{run}/tools/items"),
        "enum",
        json!(smart::BUILTIN_TOOLS),
    );
    set(
        &format!("{run}/bash_patterns"),
        "maxItems",
        json!(smart::MAX_PATTERNS),
    );
    set(
        &format!("{run}/bash_patterns/items"),
        "maxLength",
        json!(smart::MAX_PATTERN_RUNES),
    );
    set(
        "/properties/mcp/properties/description",
        "maxLength",
        json!(mcp::MAX_DESCRIPTION_RUNES),
    );
    set(
        &format!("{run}/mcp"),
        "maxItems",
        json!(smart::MAX_MCP_SERVERS),
    );
    set(
        &format!("{run}/mcp/items/properties/tools"),
        "maxItems",
        json!(smart::MAX_MCP_TOOLS),
    );
    serde_json::to_vec(&root)
}

fn insert(object: &mut Map<String, Json>, key: &str, value: Json) {
    object.insert(key.to_owned(), value);
}

/// The first rule the file's fields break; none for a command beside a prompt, which the first
/// rule reports itself.
fn broken(file: &File, models: &Catalog) -> Option<ScriptError> {
    let conflict = if file.kind == KIND_SMART {
        !file.command.is_empty()
    } else {
        !file.prompt.is_empty()
    };
    if conflict {
        return None;
    }
    check::validate(&mut file.fields(), models).err()
}

fn problem(path: &str, message: &str) -> Problem {
    Problem {
        path: path.to_owned(),
        message: message.to_owned(),
        ..Problem::default()
    }
}

/// The first rule owns every failure no other one claims.
pub(crate) fn rules(models: &Arc<Catalog>) -> Vec<Rule<File>> {
    let mut rules = Vec::with_capacity(OWNERS.len() + 1);
    let shared = Arc::clone(models);
    rules.push(Rule {
        doc: KIND_RULE,
        check: Box::new(move |file: &File, _: &Locator| {
            if file.kind != KIND_SMART && !file.prompt.is_empty() {
                let text = catalog::CORE_RUNS_SCRIPT_NO_PROMPT_BODY.text();
                return Some(problem("/prompt", text));
            }
            if file.kind == KIND_SMART && !file.command.is_empty() {
                let text = catalog::CORE_RUNS_SMART_NO_COMMAND_BODY.text();
                return Some(problem("/command", text));
            }
            let error = broken(file, &shared)?;
            let claimed = OWNERS.iter().any(|(_, names)| owns(names, error.key));
            (!claimed).then(|| problem(&error.path, &error.message))
        }),
    });
    for (doc, names) in OWNERS {
        let shared = Arc::clone(models);
        rules.push(Rule {
            doc,
            check: Box::new(move |file: &File, _: &Locator| {
                let error = broken(file, &shared)?;
                owns(names, error.key).then(|| problem(&error.path, &error.message))
            }),
        });
    }
    rules
}

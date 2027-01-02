//! A smart script's settings: defaults, bounds and the tools it may use.

use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::Duration;

use kira_base::duration::go_duration;
use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend as texts;
use kira_svc_agents::mcp::{McpTools, ToolPolicy};
use kira_svc_agents::provider::Catalog;
use kira_wire::door;
use kira_wire::scripts::{McpChoice, Smart};
use regex::Regex;

use crate::model::ScriptError;

pub const DEFAULT_BUDGET_USD: f64 = 1.0;
pub const MIN_BUDGET_USD: f64 = 0.05;
pub const MAX_BUDGET_USD: f64 = 25.0;
pub const DEFAULT_TIMEOUT: &str = "15m";
const MIN_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60);

pub const MAX_PROMPT: usize = 20_000;
pub const MAX_PATTERNS: usize = 30;
pub const MAX_PATTERN_RUNES: usize = 200;
pub const MAX_MCP_SERVERS: usize = 10;
pub const MAX_MCP_TOOLS: usize = 100;

pub const BUILTIN_TOOLS: [&str; 7] = [
    "Read",
    "Grep",
    "Glob",
    "Edit",
    "Write",
    "NotebookEdit",
    "Bash",
];

static MCP_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^[A-Za-z0-9_.-]{1,64}$").ok());

fn valid_mcp_name(name: &str) -> bool {
    MCP_NAME.as_ref().is_some_and(|re| re.is_match(name))
}

/// The servers of Kira's own tools.
const OWN_SERVERS: [&str; 2] = ["kira-studio", door::SESSION_SERVER_NAME];

const OWN_TOOLS: [&str; 7] = [
    "list",
    "describe",
    "browse_table",
    "run_query",
    "operations",
    "run_script",
    "exec",
];

/// A removed tool of Kira's own servers and what replaced it.
const MOVED_TOOLS: [(&str, &str); 9] = [
    ("list_connections", "list"),
    ("api_list_environments", "list"),
    ("kube_list_clusters", "list"),
    ("list_scripts", "list"),
    ("list_kept_variables", "list"),
    ("list_children", "describe"),
    ("kube_read", "exec"),
    ("api_request", "exec"),
    ("get_script_run", "run_script"),
];

/// For a grant on a Kira server of a tool it no longer has, the tool to use.
fn stale_tool(server: &str, tool: &str) -> Option<&'static str> {
    if !OWN_SERVERS.contains(&server) || OWN_TOOLS.contains(&tool) {
        return None;
    }
    let moved = MOVED_TOOLS.iter().find(|(from, _)| *from == tool);
    Some(moved.map_or("one of the current tools", |(_, to)| to))
}

/// The run's time limit of checked settings.
pub fn timeout(smart: &Smart) -> Duration {
    go_duration(&smart.timeout)
        .and_then(|d| Duration::try_from(d).ok())
        .unwrap_or(Duration::from_secs(15 * 60))
}

/// The tools in the provider-neutral words; `extra` are already rendered names.
pub fn tool_policy(smart: &Smart, extra: Vec<String>) -> ToolPolicy {
    ToolPolicy {
        builtins: smart.tools.clone(),
        bash_patterns: smart.bash_patterns.clone(),
        mcp: smart
            .mcp
            .iter()
            .map(|c| McpTools {
                server: c.server.clone(),
                all_tools: c.all_tools,
                tools: c.tools.clone(),
            })
            .collect(),
        extra,
    }
}

fn or_list(items: &[String]) -> String {
    match items {
        [first @ .., last] if !first.is_empty() => format!("{} or {last}", first.join(", ")),
        _ => items.concat(),
    }
}

/// Fills a smart script's defaults and bounds them; `models` are the aliases it may name.
pub(crate) fn check(smart: &mut Smart, models: &Catalog) -> Result<(), ScriptError> {
    if smart.model.is_empty() {
        smart.model.clone_from(&models.default);
    }
    if !models.valid(&smart.model) {
        let allowed = or_list(&models.aliases);
        let text = texts::CoreRunsSmartModelBody { allowed: &allowed }.to_string();
        return Err(ScriptError::filled(
            "/smart/model",
            catalog::CORE_RUNS_SMART_MODEL_BODY,
            text,
        ));
    }
    check_budget(smart)?;
    smart.timeout = smart.timeout.trim().to_owned();
    if smart.timeout.is_empty() {
        DEFAULT_TIMEOUT.clone_into(&mut smart.timeout);
    }
    let bounded = go_duration(&smart.timeout)
        .and_then(|d| Duration::try_from(d).ok())
        .is_some_and(|d| (MIN_TIMEOUT..=MAX_TIMEOUT).contains(&d));
    if !bounded {
        return Err(ScriptError::new(
            "/smart/timeout",
            catalog::CORE_RUNS_SMART_TIMEOUT_BODY,
        ));
    }
    if smart.tools.is_empty() {
        smart.tools = BUILTIN_TOOLS.map(str::to_owned).to_vec();
    }
    if let Some(i) = smart
        .tools
        .iter()
        .position(|t| !BUILTIN_TOOLS.contains(&t.as_str()))
    {
        return Err(ScriptError::new(
            format!("/smart/tools/{i}"),
            catalog::CORE_RUNS_SMART_TOOL_BODY,
        ));
    }
    smart.tools = BUILTIN_TOOLS
        .iter()
        .filter(|&&t| smart.tools.iter().any(|have| have == t))
        .map(|&t| t.to_owned())
        .collect();
    let bash = smart.tools.iter().any(|t| t == "Bash");
    check_patterns(&mut smart.bash_patterns, bash)?;
    check_servers(&mut smart.mcp)
}

fn check_budget(smart: &mut Smart) -> Result<(), ScriptError> {
    let budget = smart.max_budget_usd;
    if smart.no_cost_cap {
        smart.max_budget_usd = 0.0;
    } else if budget == 0.0 {
        smart.max_budget_usd = DEFAULT_BUDGET_USD;
    } else if budget < MIN_BUDGET_USD || budget > MAX_BUDGET_USD {
        let min = format!("{MIN_BUDGET_USD:.2}");
        let max = format!("{MAX_BUDGET_USD:.0}");
        let text = texts::CoreRunsSmartBudgetBody {
            min: &min,
            max: &max,
        }
        .to_string();
        return Err(ScriptError::filled(
            "/smart/max_budget_usd",
            catalog::CORE_RUNS_SMART_BUDGET_BODY,
            text,
        ));
    }
    Ok(())
}

fn check_patterns(patterns: &mut Vec<String>, bash: bool) -> Result<(), ScriptError> {
    const AT: &str = "/smart/bash_patterns";
    if !patterns.is_empty() && !bash {
        return Err(ScriptError::new(
            AT,
            catalog::CORE_RUNS_SMART_PATTERNS_NEED_BASH_BODY,
        ));
    }
    if patterns.len() > MAX_PATTERNS {
        let text = texts::CoreRunsSmartPatternsMaxBody { max: &MAX_PATTERNS }.to_string();
        return Err(ScriptError::filled(
            AT,
            catalog::CORE_RUNS_SMART_PATTERNS_MAX_BODY,
            text,
        ));
    }
    let mut out: Vec<String> = Vec::new();
    for (i, pattern) in patterns.iter().enumerate() {
        let at = format!("{AT}/{i}");
        let pattern = pattern.trim();
        if pattern.is_empty() || pattern.chars().count() > MAX_PATTERN_RUNES {
            let text = texts::CoreRunsSmartPatternLengthBody {
                max: &MAX_PATTERN_RUNES,
            }
            .to_string();
            return Err(ScriptError::filled(
                at,
                catalog::CORE_RUNS_SMART_PATTERN_LENGTH_BODY,
                text,
            ));
        }
        if pattern.contains([')', '\r', '\n']) {
            return Err(ScriptError::new(
                at,
                catalog::CORE_RUNS_SMART_PATTERN_CHARS_BODY,
            ));
        }
        if !out.iter().any(|have| have == pattern) {
            out.push(pattern.to_owned());
        }
    }
    *patterns = out;
    Ok(())
}

fn check_servers(choices: &mut [McpChoice]) -> Result<(), ScriptError> {
    if choices.len() > MAX_MCP_SERVERS {
        let text = texts::CoreRunsSmartMcpMaxBody {
            max: &MAX_MCP_SERVERS,
        }
        .to_string();
        return Err(ScriptError::filled(
            "/smart/mcp",
            catalog::CORE_RUNS_SMART_MCP_MAX_BODY,
            text,
        ));
    }
    let mut seen = HashSet::new();
    for (i, choice) in choices.iter_mut().enumerate() {
        let at = format!("/smart/mcp/{i}");
        if !valid_mcp_name(&choice.server) {
            return Err(ScriptError::new(
                format!("{at}/server"),
                catalog::CORE_RUNS_SMART_MCP_NAME_BODY,
            ));
        }
        if !seen.insert(choice.server.clone()) {
            return Err(ScriptError::new(
                format!("{at}/server"),
                catalog::CORE_RUNS_SMART_MCP_DUPLICATE_BODY,
            ));
        }
        if choice.all_tools {
            choice.tools.clear();
        } else {
            check_tools(choice, &at)?;
        }
    }
    Ok(())
}

fn check_tools(choice: &mut McpChoice, at: &str) -> Result<(), ScriptError> {
    let tools_at = format!("{at}/tools");
    if choice.tools.is_empty() {
        return Err(ScriptError::new(
            tools_at,
            catalog::CORE_RUNS_SMART_MCP_NEED_TOOL_BODY,
        ));
    }
    if choice.tools.len() > MAX_MCP_TOOLS {
        let text = texts::CoreRunsSmartMcpToolsMaxBody {
            max: &MAX_MCP_TOOLS,
        }
        .to_string();
        return Err(ScriptError::filled(
            tools_at,
            catalog::CORE_RUNS_SMART_MCP_TOOLS_MAX_BODY,
            text,
        ));
    }
    let mut out: Vec<String> = Vec::new();
    for (i, tool) in choice.tools.iter().enumerate() {
        let at = format!("{tools_at}/{i}");
        if !valid_mcp_name(tool) {
            return Err(ScriptError::new(
                at,
                catalog::CORE_RUNS_SMART_MCP_TOOL_NAME_BODY,
            ));
        }
        if let Some(instead) = stale_tool(&choice.server, tool) {
            let text = texts::CoreRunsSmartMcpStaleToolBody {
                server: &choice.server,
                tool,
                r#use: &instead,
            }
            .to_string();
            return Err(ScriptError::filled(
                at,
                catalog::CORE_RUNS_SMART_MCP_STALE_TOOL_BODY,
                text,
            ));
        }
        if !out.contains(tool) {
            out.push(tool.clone());
        }
    }
    choice.tools = out;
    Ok(())
}

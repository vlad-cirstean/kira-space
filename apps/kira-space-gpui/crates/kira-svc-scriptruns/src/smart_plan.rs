//! What a smart script adds to a plan: the prompt, the agent, its limits and tools, and why it
//! cannot start.

use std::sync::Arc;

use kira_agent_texts::registry::{HEADLESS_SCRIPT_REPORT_SUFFIX, HEADLESS_SPACE_SUFFIX};
use kira_base::script_vars;
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PROVIDER_GONE_BODY, CORE_SCRIPT_RUN_PROMPT_EMPTY_BODY,
};
use kira_messages::text::backend::{
    CoreAgentModelUnknownBody, CoreAgentNoCostCapBody, CoreScriptRunPromptSecretBody,
    CoreScriptRunPromptTooLongBody, CoreScriptRunSmartCapBody,
};
use kira_svc_agentcfg::servers::Presence;
use kira_svc_agentmcp::space::{FINISH_STEP, STATE, mcp_tool};
use kira_svc_agents::error::{AgentError, ErrorKind as AgentErrorKind};
use kira_svc_agents::provider::Provider;
use kira_svc_scripts::compose::compose;
use kira_svc_scripts::smart::{MAX_PROMPT, tool_policy};
use kira_wire::preview_text;
use kira_wire::scriptruns::RunArgs;
use kira_wire::scripts::{CustomScript, Param, Smart};

use crate::error::{ErrorKind, RunError};
use crate::model::RunMode;
use crate::plan::{Draft, Planner, Resolved};
use crate::task_vars;

/// How many smart runs go at once.
pub const MAX_SMART_RUNS: usize = 3;
/// The role a provider without background runs lacks, as its refusal names it.
const SMART_ROLE: &str = "smart scripts";

pub(crate) async fn apply(
    planner: &Planner,
    script: &CustomScript,
    smart: Smart,
    args: &RunArgs,
    mode: &RunMode,
    draft: &mut Draft,
) -> Result<Resolved, RunError> {
    draft.preview.body.clone_from(&script.command);
    let body = args.prompt.as_deref().map(str::trim);
    if let Some(why) = body.and_then(|body| check_prompt(body, &script.params)) {
        draft.block(why);
    }
    let body = body.unwrap_or(&script.command);
    task_vars::apply(planner.tasks.as_ref(), script, args, body, mode, draft)?;
    draft.preview.prompt = compose(body, &draft.rendered);

    let on_task = !args.task_id.is_empty();
    let texts = planner.texts.as_ref();
    let mut suffix = HEADLESS_SCRIPT_REPORT_SUFFIX.text(texts, &Default::default());
    if on_task {
        let space = HEADLESS_SPACE_SUFFIX.text(texts, &Default::default());
        suffix = format!("{space}\n\n{suffix}");
    }
    draft.preview.suffix = suffix;

    let agent = agent_for(planner, &mode.provider)?;
    if agent.headless().is_none() {
        draft.block(AgentError::missing_role(agent.label(), SMART_ROLE).to_string());
    }
    let sent = format!(
        "{}\n\n{}",
        preview_text(&draft.preview.prompt),
        draft.preview.suffix
    );
    // A run on a task ends through the board's `state` tool.
    let own = mcp_tool(if on_task { STATE } else { FINISH_STEP });
    let args = agent.tool_args(&tool_policy(&smart, agent.tool_names(&[own])));
    draft.preview.model.clone_from(&smart.model);
    draft.preview.max_budget_usd = smart.max_budget_usd;
    draft.preview.timeout.clone_from(&smart.timeout);
    draft.preview.tools = args.tools;
    draft.preview.allowed_tools = args.allowed;
    draft.preview.mcp_servers = smart.mcp.iter().map(|c| c.server.clone()).collect();

    if !draft.blocked() {
        draft.block(agent_blocker(agent.as_ref(), &smart));
    }
    if !draft.blocked() {
        let why = run_blocker(planner, agent.as_ref(), &draft.preview.mcp_servers, mode).await;
        draft.block(why);
    }
    Ok(Resolved::new(smart, agent, sent))
}

/// The provider a plan runs under: the pinned one of a resumed conversation, else the active one.
fn agent_for(planner: &Planner, pinned: &str) -> Result<Arc<dyn Provider>, RunError> {
    if pinned.is_empty() {
        return Ok(planner.agents.active());
    }
    planner.agents.of(pinned).map_err(|error| {
        if error.kind == AgentErrorKind::Gone {
            RunError::new(ErrorKind::Conflict, CORE_AGENT_PROVIDER_GONE_BODY.text())
        } else {
            RunError::internal(error.to_string())
        }
    })
}

/// Why a one-off prompt cannot run.
fn check_prompt(body: &str, params: &[Param]) -> Option<String> {
    if body.is_empty() {
        return Some(CORE_SCRIPT_RUN_PROMPT_EMPTY_BODY.text().to_owned());
    }
    if body.chars().count() > MAX_PROMPT {
        let text = CoreScriptRunPromptTooLongBody { max: &MAX_PROMPT };
        return Some(text.to_string());
    }
    let used = script_vars::vars_used(body);
    let secret = params
        .iter()
        .find(|param| param.secret && used.contains(&param.name.as_str()))?;
    let text = CoreScriptRunPromptSecretBody { name: &secret.name };
    Some(text.to_string())
}

/// What the agent itself cannot do of the script's settings, or empty.
fn agent_blocker(agent: &dyn Provider, smart: &Smart) -> String {
    let label = agent.label();
    if smart.max_budget_usd > 0.0 && !agent.caps_cost() {
        return CoreAgentNoCostCapBody { agent: &label }.to_string();
    }
    if !smart.model.is_empty() && !agent.models().valid(&smart.model) {
        let text = CoreAgentModelUnknownBody {
            agent: &label,
            model: &smart.model,
        };
        return text.to_string();
    }
    String::new()
}

/// The cap on smart runs and the ticked MCP servers that are gone, or empty. Servers are looked up
/// from the app's folder like the picker does: a run never loads a folder's `.mcp.json`.
async fn run_blocker(
    planner: &Planner,
    agent: &dyn Provider,
    servers: &[String],
    mode: &RunMode,
) -> String {
    if (planner.smart_running)() >= MAX_SMART_RUNS {
        let text = CoreScriptRunSmartCapBody {
            max: &MAX_SMART_RUNS,
        };
        return text.to_string();
    }
    let wait = !mode.informational;
    let missing = planner
        .servers
        .missing(&planner.closing, agent, &planner.home, servers, wait)
        .await;
    match missing {
        Ok(Presence::Missing(name)) => planner.servers.gone(agent, &name).to_string(),
        Ok(Presence::All | Presence::Unknown) => String::new(),
        Err(error) => error.to_string(),
    }
}

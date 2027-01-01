//! The block that lets agents run a normal script through the database MCP server.

use std::time::Duration;

use kira_base::duration::go_duration;
use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend as texts;
use kira_wire::scripts::McpAccess;

use crate::model::{KIND_SMART, ScriptError};

/// Ask the user before each agent run, or run at once.
pub const RUN_PROMPT: &str = "prompt";
pub const RUN_ALLOW: &str = "allow";

/// The agent waits for the result, or the call returns at once.
pub const MODE_SHORT: &str = "short";
pub const MODE_LONG: &str = "long";

pub const DEFAULT_TIMEOUT: &str = "30m";
pub const LONG_TIMEOUT: &str = "24h";
const MIN_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

pub const MAX_DESCRIPTION_RUNES: usize = 1000;

/// The duration of a script run or an agent's run: 1m to 24h.
pub(crate) fn run_duration(text: &str) -> Option<Duration> {
    Duration::try_from(go_duration(text)?)
        .ok()
        .filter(|d| (MIN_TIMEOUT..=MAX_TIMEOUT).contains(d))
}

/// The limit of an agent's run as text: the file's, else the mode's default.
pub fn timeout_text(access: &McpAccess) -> &str {
    if !access.timeout.is_empty() {
        &access.timeout
    } else if access.mode == MODE_LONG {
        LONG_TIMEOUT
    } else {
        DEFAULT_TIMEOUT
    }
}

pub fn timeout(access: &McpAccess) -> Duration {
    run_duration(timeout_text(access)).unwrap_or(Duration::from_secs(30 * 60))
}

/// A block that says nothing, which a file leaves out.
pub(crate) fn is_zero(access: &McpAccess) -> bool {
    !access.enabled
        && access.description.is_empty()
        && matches!(access.run.as_str(), "" | RUN_PROMPT)
        && matches!(access.mode.as_str(), "" | MODE_SHORT)
        && access.timeout.is_empty()
}

/// Checks the block, trimming it and filling its defaults.
pub(crate) fn check(access: &mut McpAccess, kind: &str) -> Result<(), ScriptError> {
    access.description = access.description.trim().to_owned();
    access.timeout = access.timeout.trim().to_owned();
    match access.run.as_str() {
        "" => RUN_PROMPT.clone_into(&mut access.run),
        RUN_PROMPT | RUN_ALLOW => {}
        _ => {
            return Err(ScriptError::new(
                "/mcp/run",
                catalog::CORE_RUNS_MCP_RUN_BODY,
            ));
        }
    }
    access.mode = access.mode.trim().to_owned();
    match access.mode.as_str() {
        "" => MODE_SHORT.clone_into(&mut access.mode),
        MODE_SHORT | MODE_LONG => {}
        _ => {
            return Err(ScriptError::new(
                "/mcp/mode",
                catalog::CORE_RUNS_MCP_MODE_BODY,
            ));
        }
    }
    if access.description.chars().count() > MAX_DESCRIPTION_RUNES {
        let text = texts::CoreRunsMcpDescriptionLongBody {
            max: &MAX_DESCRIPTION_RUNES,
        }
        .to_string();
        return Err(ScriptError::filled(
            "/mcp/description",
            catalog::CORE_RUNS_MCP_DESCRIPTION_LONG_BODY,
            text,
        ));
    }
    if !access.timeout.is_empty() && run_duration(&access.timeout).is_none() {
        return Err(ScriptError::new(
            "/mcp/timeout",
            catalog::CORE_RUNS_MCP_TIMEOUT_BODY,
        ));
    }
    if access.enabled && kind == KIND_SMART {
        return Err(ScriptError::new(
            "/mcp/enabled",
            catalog::CORE_RUNS_MCP_SMART_BODY,
        ));
    }
    Ok(())
}

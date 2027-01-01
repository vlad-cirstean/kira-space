//! The environment of a child.

use std::ffi::OsString;

use kira_process::run::Env;

use crate::mcp::MCP_CALL_TIMEOUT;

/// Each would leak the calling session into the child, which would think it is nested.
const INHERITED: [&str; 8] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD",
    "CLAUDE_ADDITIONAL_DIRECTORIES",
    "CLAUDE_PID",
    "CLAUDE_CODE_SSE_PORT",
];

pub(super) fn scrub(mut environ: Env) -> Env {
    environ.retain(|(name, _)| !INHERITED.iter().any(|inherited| name == inherited));
    environ
}

/// Lifts the CLI's 60 s limit on one MCP tool call: a tool that waits for the user outlasts it.
pub(super) fn mcp_tool_timeout() -> (OsString, OsString) {
    (
        "MCP_TOOL_TIMEOUT".into(),
        MCP_CALL_TIMEOUT.as_millis().to_string().into(),
    )
}

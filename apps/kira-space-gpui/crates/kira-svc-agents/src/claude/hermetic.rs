//! What keeps a launch away from the user's own config.
//!
//! Facts of Claude 2.1.316. `--setting-sources` gates every file source, and without `user` the
//! user's skills, commands, agents, plugins, env, hooks, permissions and MCP servers drop. Sign-in
//! stays. `--settings` and managed settings load whatever the sources say. Two things ignore the
//! sources and take a variable: claude.ai connectors and auto memory. A repository under the home
//! folder still loads the user's `CLAUDE.md` as ancestor project memory, which only
//! `claudeMdExcludes` drops; the CLI honours one `--settings`, so it rides the app's file.

use std::path::Path;

use kira_process::run::Env;

pub(super) const SOURCES: &str = "project,local";

/// What a hermetic launch sets next to `--setting-sources`.
pub(super) fn env() -> Env {
    [
        ("ENABLE_CLAUDEAI_MCP_SERVERS", "false"),
        ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ]
    .map(|(name, value)| (name.into(), value.into()))
    .to_vec()
}

/// The user's `CLAUDE.md` for `claudeMdExcludes`; none when the home folder is unknown.
pub(super) fn home_claude_md(home: Option<&Path>) -> Vec<String> {
    home.map(|home| home.join(".claude/CLAUDE.md").display().to_string())
        .into_iter()
        .collect()
}

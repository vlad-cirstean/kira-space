//! Names, models, paths and variables of the `opencode` CLI. "Verified" means seen on 1.19.5,
//! "unverified" means assumed.

use std::path::PathBuf;

use kira_process::run::Env;

use crate::lookup::{self, CliSpec};
use crate::provider::Catalog;

pub const ID: &str = "opencode";
pub(super) const COMMAND: &str = "opencode";
pub(super) const LABEL: &str = "OpenCode";

/// Omits `-m`, so the user's own model applies; ids depend on the user's logins, which a static
/// catalog cannot list.
pub(super) const DEFAULT_MODEL: &str = "default";

/// Session ids look like `ses_e6561b1c7ffeXywFgamxk8TJGD` (verified).
pub(super) const SESSION_ID_PREFIX: &str = "ses_";

/// Lowercase error substrings of `-s <unknown id>` (unverified: the probe hung on stdin).
pub(super) const RESUME_LOST_MARKERS: [&str; 3] = [
    "session not found",
    "session does not exist",
    "no session found",
];

/// Ties a child to an OpenCode session running this process (partly verified).
pub(super) const SESSION_ENV: [&str; 9] = [
    "OPENCODE",
    "OPENCODE_PID",
    "OPENCODE_CLIENT",
    "OPENCODE_TERMINAL",
    "OPENCODE_SERVER_PASSWORD",
    "OPENCODE_SERVER_USERNAME",
    "OPENCODE_WORKSPACE_ID",
    "OPENCODE_ROUTE",
    "OPENCODE_CALLER",
];

/// The config layers a run that loads no user config must not inherit (verified).
pub(super) const LAYER_ENV: [&str; 4] = [
    "OPENCODE_CONFIG",
    "OPENCODE_CONFIG_DIR",
    "OPENCODE_CONFIG_CONTENT",
    "OPENCODE_PERMISSION",
];

/// The layer the hook plugin rides, added after the command, so a hermetic launch never unsets it.
pub(super) const HOOK_CONFIG_DIR_ENV: &str = "OPENCODE_CONFIG_DIR";

/// `{env:HOME}` expands in the inline config text, so a value holding one of these is refused.
pub(super) const SUBSTITUTION_MARKS: [&str; 2] = ["{env:", "{file:"];

/// The most of the inline config document: Linux caps one environment string at 128 KiB.
pub(super) const MAX_CONFIG_CONTENT: usize = 64 << 10;

/// A hermetic launch that keeps project config: the user's `CLAUDE.md` stays out. The user's
/// skills cannot be dropped alone, and `~/.opencode` still loads.
pub(super) const HERMETIC_ENV: (&str, &str) = ("OPENCODE_DISABLE_CLAUDE_CODE_PROMPT", "1");

/// The built-in tool ids a run can turn off (verified).
pub(super) const BUILTIN_IDS: [&str; 10] = [
    "bash",
    "read",
    "glob",
    "grep",
    "edit",
    "write",
    "task",
    "webfetch",
    "todowrite",
    "skill",
];

/// The permission ids a Kira (Claude) tool name covers (verified; `websearch` unverified).
pub(super) fn builtin_tool(name: &str) -> Option<&'static str> {
    Some(match name {
        "Read" => "read",
        "Glob" => "glob",
        "Grep" => "grep",
        "Edit" | "MultiEdit" | "NotebookEdit" => "edit",
        "Write" => "write",
        "Bash" => "bash",
        "WebFetch" => "webfetch",
        "WebSearch" => "websearch",
        "TodoWrite" => "todowrite",
        "Task" => "task",
        "Skill" => "skill",
        _ => return None,
    })
}

/// The system-wide install paths (unverified).
pub fn default_system_paths() -> Vec<PathBuf> {
    ["/usr/local/bin/opencode", "/opt/homebrew/bin/opencode"]
        .map(PathBuf::from)
        .to_vec()
}

/// The lookup of the CLI: the home installs (unverified), then `system_paths`.
pub(super) fn cli_spec<'a>(env: &Env, system_paths: &[PathBuf]) -> CliSpec<'a> {
    let own = lookup::home(env).into_iter().flat_map(|home| {
        [
            ".opencode/bin/opencode",
            ".local/bin/opencode",
            ".bun/bin/opencode",
        ]
        .map(|at| home.join(at))
    });
    CliSpec {
        name: COMMAND,
        product: LABEL,
        candidates: own.chain(system_paths.iter().cloned()).collect(),
    }
}

/// No efforts: the TUI takes `-m` but no effort flag; `--variant` belongs to `opencode run` only.
pub(super) fn catalog() -> Catalog {
    Catalog {
        aliases: vec![DEFAULT_MODEL.to_owned()],
        default: DEFAULT_MODEL.to_owned(),
        efforts: Vec::new(),
        full_id_prefix: String::new(),
    }
}

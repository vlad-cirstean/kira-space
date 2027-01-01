//! Names, models and flags of the `claude` CLI.

use std::path::PathBuf;

use kira_process::run::Env;

use crate::lookup::{self, CliSpec};
use crate::provider::Catalog;

pub const ID: &str = "claude";
pub(super) const COMMAND: &str = "claude";
pub(super) const LABEL: &str = "Claude";
pub(super) const PRODUCT: &str = "Claude Code";

/// A CLI that drops it fails the launch with "unknown option", never silently.
pub(super) const APPEND_SYSTEM_PROMPT_FILE: &str = "--append-system-prompt-file";

/// The places a desktop app's `PATH` never holds.
pub fn default_system_paths() -> Vec<PathBuf> {
    ["/usr/local/bin/claude", "/opt/homebrew/bin/claude"]
        .map(PathBuf::from)
        .to_vec()
}

/// The lookup of the CLI: the user's own install places, then `system_paths`.
pub(super) fn cli_spec<'a>(env: &Env, system_paths: &[PathBuf]) -> CliSpec<'a> {
    let own = lookup::home(env)
        .into_iter()
        .flat_map(|home| [".claude/local/claude", ".local/bin/claude"].map(|at| home.join(at)));
    CliSpec {
        name: COMMAND,
        product: PRODUCT,
        candidates: own.chain(system_paths.iter().cloned()).collect(),
    }
}

/// The aliases the CLI resolves to the current model of that family.
pub(super) fn catalog() -> Catalog {
    let list = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
    Catalog {
        aliases: list(&["haiku", "sonnet", "opus"]),
        default: "sonnet".to_owned(),
        efforts: list(&["low", "medium", "high", "xhigh", "max"]),
        full_id_prefix: "claude-".to_owned(),
    }
}

pub(super) fn model_label(alias: &str) -> String {
    let mut chars = alias.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

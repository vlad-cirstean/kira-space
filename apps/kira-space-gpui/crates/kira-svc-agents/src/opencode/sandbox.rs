//! What `opencode` needs inside a confined run. Only names of places: nothing here reads a file.

use std::path::{Path, PathBuf};

use crate::sandbox::{ApiHosts, SandboxNeeds, install_prefix};

/// The home folders the CLI reads and writes, config first (verified).
const CONFIG_DIRS: [&str; 4] = [
    ".config/opencode",
    ".local/share/opencode",
    ".local/state/opencode",
    ".cache/opencode",
];

/// Config entries that run code or hold instructions, so a confined run never writes them (the
/// plugin folders are unverified).
const PROTECT_FILES: [&str; 3] = ["opencode.json", "opencode.jsonc", "AGENTS.md"];
const PROTECT_DIRS: [&str; 5] = ["plugin", "plugins", "agent", "command", "mode"];

/// The model API domains a run with the network off may reach (unverified).
const API_SUFFIXES: [&str; 11] = [
    "opencode.ai",
    "models.dev",
    "anthropic.com",
    "openai.com",
    "googleapis.com",
    "openrouter.ai",
    "githubcopilot.com",
    "x.ai",
    "groq.com",
    "mistral.ai",
    "deepseek.com",
];

pub(super) fn needs(home: &Path, bin: Option<&Path>) -> SandboxNeeds {
    let mut needs = SandboxNeeds {
        install_prefix: bin.and_then(install_prefix),
        quiet_env: [
            "OPENCODE_DISABLE_AUTOUPDATE=1",
            "OPENCODE_DISABLE_LSP_DOWNLOAD=1",
        ]
        .map(str::to_owned)
        .to_vec(),
        ..SandboxNeeds::default()
    };
    if home.as_os_str().is_empty() {
        return needs;
    }
    needs.config_dirs = CONFIG_DIRS.map(|dir| home.join(dir)).to_vec();
    needs.protect_files = PROTECT_FILES.map(PathBuf::from).to_vec();
    needs.protect_dirs = PROTECT_DIRS.map(PathBuf::from).to_vec();
    needs
}

/// The base-URL variables of each model provider are unknown, so only the domains.
pub(super) fn api_hosts(_getenv: &dyn Fn(&str) -> Option<String>) -> ApiHosts {
    ApiHosts {
        exact: Vec::new(),
        suffixes: API_SUFFIXES.map(str::to_owned).to_vec(),
    }
}

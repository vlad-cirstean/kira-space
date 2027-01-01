//! The modules a shared repository may hold, in order, their modes and which files sync.

/// The module names a sync can carry. `repos` syncs by origin URL, entry by entry.
pub const SYNC_MODULES: [&str; 8] = [
    "connections",
    "api",
    "environments",
    "runs",
    "workflows",
    "agent",
    "prompts",
    "repos",
];

pub const MODE_LOCAL: &str = "local";
pub const MODE_SHARED: &str = "shared";
pub const MODE_COMBINED: &str = "combined";

pub const REPOS: &str = "repos";
pub const AGENT_SETTINGS: &str = "settings.yaml";
pub const AGENT_CONTEXT: &str = "context.md";
pub const PROMPTS_FILE: &str = "llm-prompts.json";
pub const MANIFEST_FILE: &str = "kira-config.yaml";

pub fn is_entry_module(module: &str) -> bool {
    matches!(module, "agent" | "prompts" | "repos")
}

/// The modes a module offers; none for an unknown one.
pub fn modes_of(module: &str) -> &'static [&'static str] {
    match module {
        _ if !SYNC_MODULES.contains(&module) => &[],
        // A repos file merges into a differently named local file, never whole.
        REPOS => &[MODE_LOCAL, MODE_COMBINED],
        _ if is_entry_module(module) => &[MODE_LOCAL, MODE_SHARED, MODE_COMBINED],
        _ => &[MODE_LOCAL, MODE_SHARED],
    }
}

pub fn valid_mode(module: &str, mode: &str) -> bool {
    modes_of(module).contains(&mode)
}

pub fn default_mode(module: &str) -> &'static str {
    if is_entry_module(module) {
        MODE_COMBINED
    } else {
        MODE_SHARED
    }
}

/// Modules whose content starts processes.
pub fn runs_commands(module: &str) -> bool {
    matches!(module, "runs" | "workflows")
}

fn plain_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=128).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b))
}

/// Whether a shared file of `module` is read: `*.yaml`, plus `*.md` playbooks in workflows. Hidden
/// files, the generated docs file and `*.local.yaml` never are.
pub fn syncable_file(module: &str, name: &str) -> bool {
    if !plain_name(name) || name == "AGENTS.md" || name.ends_with(".local.yaml") {
        return false;
    }
    match module {
        "agent" => name == AGENT_SETTINGS || name == AGENT_CONTEXT,
        "prompts" => name == PROMPTS_FILE,
        _ => name.ends_with(".yaml") || module == "workflows" && name.ends_with(".md"),
    }
}

/// Whether a file is merged entry by entry: a combined settings or prompts file.
pub fn is_entry_file(module: &str, file: &str, mode: &str) -> bool {
    mode == MODE_COMBINED
        && (module == "agent" && file == AGENT_SETTINGS
            || module == "prompts" && file == PROMPTS_FILE)
}

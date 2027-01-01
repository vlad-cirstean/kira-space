//! What `claude` needs inside a confined run. Only names of places: nothing here reads a file.

use std::path::{Path, PathBuf};

use url::Url;

use crate::sandbox::{ApiHosts, SandboxNeeds, install_prefix};

const CONFIG_FILES: [&str; 4] = [
    "settings.json",
    "settings.local.json",
    "CLAUDE.md",
    "keybindings.json",
];
/// Hooks and other code of the user's config run unconfined.
const EXTENSION_DIRS: [&str; 6] = [
    "commands",
    "agents",
    "skills",
    "plugins",
    "hooks",
    "output-styles",
];

pub(super) fn needs(home: &Path, bin: Option<&Path>) -> SandboxNeeds {
    let mut needs = SandboxNeeds {
        install_prefix: bin.and_then(install_prefix),
        quiet_env: [
            "DISABLE_TELEMETRY=1",
            "DISABLE_ERROR_REPORTING=1",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1",
        ]
        .map(str::to_owned)
        .to_vec(),
        ..SandboxNeeds::default()
    };
    if home.as_os_str().is_empty() {
        return needs;
    }
    needs.config_dirs = vec![home.join(".claude")];
    needs.config_files = vec![home.join(".claude.json").display().to_string()];
    needs.protect_files = CONFIG_FILES.map(PathBuf::from).to_vec();
    needs.protect_dirs = EXTENSION_DIRS.map(PathBuf::from).to_vec();
    needs
}

/// The vendor's domains, the hosts of the base-URL variables, and the exact runtime and sign-in
/// hosts of a cloud provider that is switched on. A whole cloud suffix would let a run with the
/// network off reach any bucket or API of the account.
pub(super) fn api_hosts(getenv: &dyn Fn(&str) -> Option<String>) -> ApiHosts {
    let var = |name: &str| getenv(name).unwrap_or_default();
    let mut exact: Vec<String> = [
        "ANTHROPIC_BASE_URL",
        "ANTHROPIC_BEDROCK_BASE_URL",
        "ANTHROPIC_VERTEX_BASE_URL",
    ]
    .iter()
    .filter_map(|name| Url::parse(&var(name)).ok())
    .filter_map(|url| {
        let host = url.host_str()?.trim_matches(['[', ']']).to_lowercase();
        (!host.is_empty()).then_some(host)
    })
    .collect();
    let suffixes = ["anthropic.com", "claude.ai", "claude.com"]
        .map(str::to_owned)
        .to_vec();
    if var("CLAUDE_CODE_USE_BEDROCK") == "1" {
        let mut region = var("AWS_REGION");
        if region.is_empty() {
            region = var("AWS_DEFAULT_REGION");
        }
        if is_region(&region) {
            exact.extend(
                ["bedrock-runtime", "bedrock", "sts"]
                    .map(|service| format!("{service}.{region}.amazonaws.com")),
            );
        }
    }
    if var("CLAUDE_CODE_USE_VERTEX") == "1" {
        exact.extend(["aiplatform.googleapis.com", "oauth2.googleapis.com"].map(str::to_owned));
        let region = var("CLOUD_ML_REGION");
        if is_region(&region) && region != "global" {
            exact.push(format!("{region}-aiplatform.googleapis.com"));
        }
    }
    ApiHosts { exact, suffixes }
}

/// Keeps a malformed variable from shaping a host name.
fn is_region(region: &str) -> bool {
    !region.is_empty()
        && region
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

//! What backs the profile on every platform, and the only layer where it is not enforced: the
//! agent's permission flags and the environment of the run.

use std::path::{Path, PathBuf};

use kira_files::Service;
use kira_svc_agents::sandbox::SandboxDenyInput;

use crate::owner::NetworkMode;
use crate::policy::{Access, Policy, append_unique, join};
use crate::proxy::ProxyUrl;
use crate::runtime::Runtime;

/// The permission flags of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub add_dirs: Vec<String>,
    /// Tool denials in Kira's tool vocabulary.
    pub disallowed: Vec<String>,
}

pub fn flags(policy: &Policy, runtime: &Runtime) -> Flags {
    let mut add_dirs = Vec::new();
    append_unique(&mut add_dirs, &policy.read);
    append_unique(&mut add_dirs, &policy.allow);
    append_unique(&mut add_dirs, std::slice::from_ref(&policy.scratch));
    let disallowed = runtime.provider.as_ref().map_or_else(Vec::new, |agent| {
        let input = SandboxDenyInput {
            // A read run must edit its allowed task folder, and a blanket tool deny beats the
            // added folder, so only the read folders are denied then.
            read_only: policy.access == Access::Read && policy.allow.is_empty(),
            read: policy
                .read
                .iter()
                .chain(&policy.read_given)
                .map(PathBuf::from)
                .collect(),
            network_on: policy.network != NetworkMode::Off,
            harden: policy.harden,
            home: (!runtime.home.is_empty()).then(|| PathBuf::from(&runtime.home)),
        };
        agent.sandbox_denies(&input, &|path: &Path| Service::spellings(path))
    });
    Flags {
        add_dirs,
        disallowed,
    }
}

/// The run's environment overrides. `proxy` is set when the network is not on; its URL holds the
/// run's token, so the result is never logged.
pub fn env(policy: &Policy, runtime: &Runtime, proxy: Option<&ProxyUrl>) -> Vec<(String, String)> {
    let cache = |name: &str| join(&policy.cache, name);
    let mut env: Vec<(String, String)> = [
        ("TMPDIR", join(&policy.scratch, "tmp")),
        ("XDG_CACHE_HOME", cache("xdg")),
        ("GOCACHE", cache("go-build")),
        ("GOMODCACHE", cache("gomod")),
        ("GOFLAGS", "-modcacherw".to_owned()),
        ("npm_config_cache", cache("npm")),
        ("BUN_INSTALL_CACHE_DIR", cache("bun")),
        ("PIP_CACHE_DIR", cache("pip")),
        ("YARN_CACHE_FOLDER", cache("yarn")),
        ("GIT_CONFIG_COUNT", "2".to_owned()),
        ("GIT_CONFIG_KEY_0", "gc.auto".to_owned()),
        ("GIT_CONFIG_VALUE_0", "0".to_owned()),
        ("GIT_CONFIG_KEY_1", "maintenance.auto".to_owned()),
        ("GIT_CONFIG_VALUE_1", "false".to_owned()),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    let mut set = |name: &str, value: &str| env.push((name.to_owned(), value.to_owned()));
    if policy.access == Access::Read {
        set("GIT_OPTIONAL_LOCKS", "0");
    }
    for name in harden_unset(policy) {
        set(&name, "");
    }
    if let Some(url) = proxy {
        for name in ["HTTPS_PROXY", "HTTP_PROXY", "https_proxy", "http_proxy"] {
            set(name, url.expose());
        }
        set("NO_PROXY", "localhost,127.0.0.1,::1");
        for entry in &runtime.agent.quiet_env {
            let (name, value) = entry.split_once('=').unwrap_or((entry, ""));
            set(name, value);
        }
    }
    env
}

/// The environment a hardened run loses: the SSH agent socket.
pub fn harden_unset(policy: &Policy) -> Vec<String> {
    if policy.harden {
        vec!["SSH_AUTH_SOCK".to_owned()]
    } else {
        Vec::new()
    }
}

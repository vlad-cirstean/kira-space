//! The one sandbox setting of a task, shared by every agent that runs in it, and the policy input
//! it gives for a launch's places.

use std::net::IpAddr;

use kira_wire::adewire::{LaunchSandbox, SandboxCoverage};

use crate::enforcer::Support;
use crate::policy::{Access, PolicyInput};

/// Everything (`on`), the model API only (`off`), or the model API plus the owner's hosts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkMode {
    On,
    #[default]
    Off,
    Allowlist,
}

impl NetworkMode {
    /// The owner's choice; an unknown one is `on`.
    pub fn of_owner(text: &str) -> Self {
        match text {
            "off" => Self::Off,
            "allowlist" => Self::Allowlist,
            _ => Self::On,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Allowlist => "allowlist",
        }
    }
}

/// The proxy admits port 443 only.
pub const MAX_HOSTS: usize = 64;
const MAX_HOST_LEN: usize = 253;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owner {
    pub access: Access,
    pub harden: bool,
    pub network: NetworkMode,
    /// Exact hosts or `*.domain` suffixes; read only with the allowlist mode.
    pub hosts: Vec<String>,
}

impl Owner {
    /// An unknown access is off, an unknown network on.
    pub fn from_wire(wire: &LaunchSandbox) -> Self {
        Self {
            access: Access::of_owner(&wire.access),
            harden: wire.harden,
            network: NetworkMode::of_owner(&wire.network),
            hosts: wire.hosts.clone(),
        }
        .normalized()
    }

    /// Cleans the host list: trimmed, lower case, no empty and no second entry.
    pub fn normalized(&self) -> Self {
        let mut hosts: Vec<String> = Vec::new();
        for host in &self.hosts {
            let host = host.trim().to_lowercase();
            if !host.is_empty() && !hosts.contains(&host) {
                hosts.push(host);
            }
        }
        Self {
            hosts,
            ..self.clone()
        }
    }

    /// Whether the owner's extra denies apply; they need a sandbox.
    pub fn hardened(&self) -> bool {
        self.harden && self.access != Access::Off
    }
}

/// The folders a launch hands the resolver.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// Written with write access, read with read access.
    pub worktrees: Vec<String>,
    /// The task's files folder; always writable.
    pub task_folder: Option<String>,
    /// The folder the task's own worktrees are created under.
    pub task_worktrees: Option<String>,
    /// Roots of the task's repos; with write access the run writes their git common dirs, so
    /// `git worktree add` and `remove` work in every repo of the task.
    pub git_roots: Vec<String>,
    /// Kira's derived task files.
    pub deny_write: Vec<String>,
    /// Read only: a clone's config steers git outside the sandbox.
    pub clone_root: Option<String>,
}

/// The policy input of the owner's choice at these places; `None` when the access is off. The
/// caller adds the run's own files, scratch and ports.
pub fn owner_policy(owner: &Owner, places: &Places) -> Option<PolicyInput> {
    let owner = owner.normalized();
    if owner.access == Access::Off {
        return None;
    }
    let write = owner.access == Access::Write;
    let mut read = Vec::new();
    let mut allow = Vec::new();
    allow.extend(filled(&places.task_folder));
    if let Some(folder) = filled(&places.task_worktrees) {
        if write {
            allow.push(folder);
        } else {
            read.push(folder);
        }
    }
    read.extend(filled(&places.clone_root));
    Some(PolicyInput {
        access: owner.access,
        harden: owner.harden,
        network: owner.network,
        hosts: if owner.network == NetworkMode::Allowlist {
            owner.hosts
        } else {
            Vec::new()
        },
        worktrees: places.worktrees.clone(),
        git_roots: if write {
            places.git_roots.clone()
        } else {
            Vec::new()
        },
        deny_write: places.deny_write.clone(),
        read,
        allow,
        ..PolicyInput::default()
    })
}

fn filled(path: &Option<String>) -> Option<String> {
    path.clone().filter(|path| !path.is_empty())
}

/// At most [`MAX_HOSTS`] entries, each valid.
pub fn check_hosts(hosts: &[String]) -> Result<(), String> {
    if hosts.len() > MAX_HOSTS {
        return Err(format!("at most {MAX_HOSTS} hosts"));
    }
    hosts.iter().try_for_each(|host| check_host(host))
}

/// Takes `example.com` (exact) or `*.example.com` (the domain and its subdomains): no scheme,
/// port, path or IP address.
pub fn check_host(host: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("host {host:?}: {why}"));
    let (name, wild) = match host.strip_prefix("*.") {
        Some(name) => (name, true),
        None => (host, false),
    };
    if host.len() > MAX_HOST_LEN {
        return bad("too long");
    }
    if name.parse::<IpAddr>().is_ok() {
        return bad("an IP address is not allowed");
    }
    let labels: Vec<&str> = name.split('.').collect();
    if wild && labels.len() < 2 {
        return bad("a wildcard needs a domain of two labels");
    }
    for label in labels {
        let fits = !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !fits {
            return bad("not a host name");
        }
    }
    Ok(())
}

/// Owner hosts as exact names and `*.` domain suffixes.
pub fn split_hosts(hosts: &[String]) -> (Vec<String>, Vec<String>) {
    let mut exact = Vec::new();
    let mut suffixes = Vec::new();
    for host in hosts {
        match host.strip_prefix("*.") {
            Some(suffix) => suffixes.push(suffix.to_owned()),
            None => exact.push(host.clone()),
        }
    }
    (exact, suffixes)
}

const ENFORCED: &str = "enforced";
const ADVISORY: &str = "advisory";

/// Per setting, whether the platform enforces it or only asks the agent to comply. Where the
/// profile is enforced every setting is; elsewhere the tool denials, the added folders and the
/// proxy environment only steer a cooperating tool.
pub fn coverage(support: &Support) -> SandboxCoverage {
    let level = if support.enforced { ENFORCED } else { ADVISORY };
    SandboxCoverage {
        access: level.to_owned(),
        network: level.to_owned(),
        harden: level.to_owned(),
    }
}

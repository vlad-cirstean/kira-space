//! Where each provider's user-level files are. The one place that spells their names.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use kira_files::Service;
use tokio_util::sync::CancellationToken;

use crate::port::Port;

pub const CLAUDE: &str = "claude";
pub const OPENCODE: &str = "opencode";
/// The providers with an import and an export, in listed order.
pub const PROVIDERS: [&str; 2] = [CLAUDE, OPENCODE];

pub const ROLE_SETTINGS: &str = "settings";
pub const ROLE_CONTEXT: &str = "context";
/// Claude's main config file, which Kira reads servers from and never writes.
pub const ROLE_MCP: &str = "mcp";
pub const ROLE_CONFIG: &str = "config";

const CLAUDE_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";
const XDG_VAR: &str = "XDG_CONFIG_HOME";
/// The config file names OpenCode loads, the winner first.
const OPENCODE_NAMES: [&str; 3] = ["opencode.jsonc", "opencode.json", "config.json"];

pub struct Target {
    pub role: &'static str,
    pub path: PathBuf,
}

impl Target {
    pub fn exists(&self) -> bool {
        Service::host().stat(&self.path).is_ok()
    }
}

pub struct Targets {
    pub files: Vec<Target>,
    /// `CLAUDE_CONFIG_DIR` when it is set, for a CLI run that must see the same folder.
    pub config_dir: Option<PathBuf>,
}

impl Targets {
    pub fn path(&self, role: &str) -> Option<&Path> {
        self.files
            .iter()
            .find(|target| target.role == role)
            .map(|target| target.path.as_path())
    }
}

fn target(role: &'static str, path: PathBuf) -> Target {
    Target { role, path }
}

impl Port {
    /// The variables as the login shell has them, else this process's. An absent one is left out.
    pub async fn env(
        &self,
        cancel: &CancellationToken,
        names: &[&str],
    ) -> HashMap<String, OsString> {
        // A shell that cannot be asked leaves the process's own values.
        let mut out = self
            .options
            .shell
            .probe(cancel, names)
            .await
            .unwrap_or_default();
        for name in names {
            if out.contains_key(*name) {
                continue;
            }
            let found = self.options.environ.iter().find(|(key, _)| key == name);
            if let Some((_, value)) = found {
                out.insert((*name).to_owned(), value.clone());
            }
        }
        out
    }

    /// The folder `name` points to; `None` when it is unset or empty.
    async fn dir_var(&self, cancel: &CancellationToken, name: &str) -> Option<PathBuf> {
        let value = self.env(cancel, &[name]).await.remove(name)?;
        (!value.is_empty()).then(|| PathBuf::from(value))
    }

    /// `provider`'s files, existing or not; `None` for a provider without any.
    pub async fn targets(&self, cancel: &CancellationToken, provider: &str) -> Option<Targets> {
        match provider {
            CLAUDE => Some(self.claude_targets(cancel).await),
            OPENCODE => Some(self.opencode_targets(cancel).await),
            _ => None,
        }
    }

    async fn claude_targets(&self, cancel: &CancellationToken) -> Targets {
        let config_dir = self.dir_var(cancel, CLAUDE_DIR_VAR).await;
        let home = &self.options.home;
        let dir = config_dir.clone().unwrap_or_else(|| home.join(".claude"));
        let main = config_dir.as_deref().unwrap_or(home).join(".claude.json");
        Targets {
            files: vec![
                target(ROLE_SETTINGS, dir.join("settings.json")),
                target(ROLE_CONTEXT, dir.join("CLAUDE.md")),
                target(ROLE_MCP, main),
            ],
            config_dir,
        }
    }

    /// The config file is the winning existing one, else a new `opencode.json`.
    async fn opencode_targets(&self, cancel: &CancellationToken) -> Targets {
        let base = self.dir_var(cancel, XDG_VAR).await;
        let dir = base
            .unwrap_or_else(|| self.options.home.join(".config"))
            .join(OPENCODE);
        let config = OPENCODE_NAMES
            .iter()
            .map(|name| dir.join(name))
            .find(|path| Service::host().stat(path).is_ok())
            .unwrap_or_else(|| dir.join("opencode.json"));
        Targets {
            files: vec![
                target(ROLE_CONFIG, config),
                target(ROLE_CONTEXT, dir.join("AGENTS.md")),
            ],
            config_dir: None,
        }
    }

    /// `path` with the home folder shown as `~`.
    pub fn display(&self, path: &Path) -> String {
        match path.strip_prefix(&self.options.home) {
            Ok(rest) if !self.options.home.as_os_str().is_empty() => {
                if rest.as_os_str().is_empty() {
                    "~".to_owned()
                } else {
                    format!("~/{}", rest.display())
                }
            }
            _ => path.display().to_string(),
        }
    }
}

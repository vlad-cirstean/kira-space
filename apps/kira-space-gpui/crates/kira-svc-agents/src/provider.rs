//! One agent harness. Callers depend on the narrowest role and never name an agent.
//!
//! An optional role is a method that answers `None`. A provider that has the role overrides it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use futures_util::future::BoxFuture;
use kira_wire::harness::{AgentEvent, EventKind};
use tokio_util::sync::CancellationToken;

use crate::error::AgentError;
use crate::headless::{Headless, RateLimits};
use crate::hermetic::Isolator;
use crate::hooks::HookHost;
use crate::interactive::Interactive;
use crate::mcp::{McpHost, McpServer, ToolLoader};
use crate::sandbox::Sandboxed;
use crate::spawn::Streamer;

/// The provider used when none is configured or the configured one is unknown.
pub const DEFAULT_PROVIDER: &str = "claude";

pub trait Provider: Locator + Interactive + Sandboxed + McpHost {
    /// The `agent.provider` setting value.
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    /// The CLI's name as a user types it.
    fn command(&self) -> &'static str;
    /// The product's full name.
    fn product_label(&self) -> &'static str;
    /// The command line of a background run as a user reads it.
    fn headless_label(&self) -> &'static str;
    fn model_label(&self, alias: &str) -> String;
    fn models(&self) -> Catalog;

    fn headless(&self) -> Option<&dyn Headless> {
        None
    }
    fn streamer(&self) -> Option<&dyn Streamer> {
        None
    }
    fn model_lister(&self) -> Option<&dyn ModelLister> {
        None
    }
    fn settings_host(&self) -> Option<&dyn SettingsHost> {
        None
    }
    fn hook_host(&self) -> Option<&dyn HookHost> {
        None
    }
    /// Only a provider with a codec runs its terminals on a runner.
    fn hook_codec(&self) -> Option<&dyn HookCodec> {
        None
    }
    fn isolator(&self) -> Option<&dyn Isolator> {
        None
    }
    fn session_locator(&self) -> Option<&dyn SessionLocator> {
        None
    }
    fn tool_loader(&self) -> Option<&dyn ToolLoader> {
        None
    }

    /// Whether a headless run can have a cost cap.
    fn caps_cost(&self) -> bool {
        true
    }
    /// Its prompt events carry the prompt, so a mail mark in one proves the agent took the paste.
    fn echoes_prompt(&self) -> bool {
        false
    }
    /// Its interactive sessions report events.
    fn reports_hooks(&self) -> bool {
        false
    }
    /// It reports the account's rate-limit windows.
    fn usage_windows(&self) -> bool {
        false
    }
    /// A resumed conversation keeps the context it started with, not the current file.
    fn keeps_context_on_resume(&self) -> bool {
        false
    }
    /// It reads the session brief from a file at launch, not as a hook answer.
    fn takes_brief_file(&self) -> bool {
        false
    }
}

pub trait Locator: Send + Sync {
    /// The agent CLI as a launch finds it. An absolute `bin` is tried alone; empty means the
    /// provider's own.
    fn locate<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        bin: &'a str,
    ) -> BoxFuture<'a, Result<PathBuf, AgentError>>;
    /// The quick check, without the login shell.
    fn available(&self) -> Result<(), AgentError>;
}

/// A provider's model aliases.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub aliases: Vec<String>,
    /// Used when none is chosen.
    pub default: String,
    /// Effort levels of an interactive launch; empty means it takes none.
    pub efforts: Vec<String>,
    /// Marks a full model id the provider resolves itself; empty means only aliases are valid.
    pub full_id_prefix: String,
}

impl Catalog {
    pub fn valid(&self, model: &str) -> bool {
        self.aliases.iter().any(|alias| alias == model)
    }

    /// Refuses a model that is neither an alias nor a full id; empty means the default.
    pub fn check_model(&self, model: &str) -> Result<(), AgentError> {
        let full =
            !self.full_id_prefix.is_empty() && model.starts_with(self.full_id_prefix.as_str());
        if model.is_empty() || self.valid(model) || full {
            return Ok(());
        }
        Err(unknown_model(model, &self.aliases))
    }

    /// Refuses an effort the provider does not take; empty means the default.
    pub fn check_effort(&self, effort: &str) -> Result<(), AgentError> {
        if effort.is_empty() || self.efforts.iter().any(|known| known == effort) {
            return Ok(());
        }
        Err(AgentError::failed(if self.efforts.is_empty() {
            format!(
                "effort {effort:?} refused: this provider takes no effort level on an interactive launch"
            )
        } else {
            format!(
                "unknown effort {effort:?}; valid: {}",
                self.efforts.join(", ")
            )
        }))
    }
}

fn unknown_model(model: &str, valid: &[String]) -> AgentError {
    AgentError::failed(format!(
        "unknown model {model:?}; valid: {}",
        valid.join(", ")
    ))
}

/// A provider whose model ids depend on the user's logins and are listed by its CLI.
pub trait ModelLister: Send + Sync {
    fn list_models<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        bin: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, AgentError>>;
}

/// Checks model and effort against what `provider` offers. `Ok(false)`: the provider lists its
/// models, the list was unavailable, and the model was accepted as given.
pub async fn check_launch(
    cancel: &CancellationToken,
    provider: &dyn Provider,
    bin: &str,
    model: &str,
    effort: &str,
) -> Result<bool, AgentError> {
    let catalog = provider.models();
    catalog.check_effort(effort)?;
    if model.is_empty() || catalog.valid(model) {
        return Ok(true);
    }
    let Some(lister) = provider.model_lister() else {
        return catalog.check_model(model).map(|()| true);
    };
    let listed = lister.list_models(cancel, bin).await;
    let ids = match listed {
        Ok(ids) if !ids.is_empty() => ids,
        other => {
            let reason = other.err().map(|error| error.message).unwrap_or_default();
            tracing::warn!(
                scope = "harness",
                provider = provider.id(),
                err = %reason,
                "agent: model list unavailable"
            );
            return Ok(false);
        }
    };
    if ids.iter().any(|id| id == model) {
        return Ok(true);
    }
    Err(unknown_model(model, &[catalog.aliases, ids].concat()))
}

/// A provider that assigns the interactive session id after the launch.
pub trait SessionLocator: Send + Sync {
    /// The id of the one session of `query.cwd` started at or after `query.since` and not taken.
    fn find_session<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        query: SessionQuery<'a>,
    ) -> BoxFuture<'a, Result<String, AgentError>>;
}

pub struct SessionQuery<'a> {
    pub cwd: &'a Path,
    pub since: SystemTime,
    /// Whether another record already owns the id.
    pub taken: &'a (dyn Fn(&str) -> bool + Send + Sync),
}

/// Whether `id` is safe in a later shell command: 1 to 128 ASCII letters, digits, `_`, `.`, `-`.
pub fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

pub trait SettingsHost: Send + Sync {
    /// The provider's `settings.yaml` section as JSON Schema (2020-12), with no `$ref` or `$defs`:
    /// it is embedded under the provider's id.
    fn settings_schema(&self) -> &'static str;
    /// Renders `settings` for one launch kind. It writes nothing.
    fn render_settings(
        &self,
        settings: &AgentSettings,
        kind: LaunchKind,
    ) -> Result<NativeConfig, AgentError>;
    fn kira_adds(&self) -> Vec<String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchKind {
    /// A TUI session.
    Interactive,
    /// An unattended run.
    Headless,
}

/// No `Debug`: the values can carry a secret.
#[derive(Clone, Default)]
pub struct AgentSettings {
    /// Resolved values, or the references as typed for the settings view.
    pub env: BTreeMap<String, String>,
    pub mcp: Vec<McpServer>,
    /// Tool permissions in Kira's tool vocabulary.
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    /// The common hooks but the provider's skipped ones.
    pub hooks: Vec<UserHook>,
    /// The provider's own section as JSON text; empty when there is none.
    pub section: String,
    /// The launch skips the user's own agent config.
    pub hermetic: bool,
}

/// One hook command of the user; Kira's own hooks are never one.
#[derive(Clone, Default)]
pub struct UserHook {
    pub name: String,
    pub matcher: String,
    pub command: String,
    pub event: EventKind,
    pub timeout_sec: i64,
}

/// What a provider gets for one launch, before Kira writes any file. No `Debug`: `env` can carry a
/// secret.
#[derive(Clone, Default)]
pub struct NativeConfig {
    pub files: Vec<NativeFile>,
    pub env: Vec<(String, String)>,
    /// Settings that are not applied, for the settings view.
    pub notes: Vec<String>,
}

#[derive(Clone, Default)]
pub struct NativeFile {
    pub role: String,
    pub name: String,
    pub data: Vec<u8>,
    /// The bytes go through the environment, so Kira writes no file.
    pub inline: bool,
}

/// [`NativeConfig`] after Kira wrote its files with mode 0600. No `Debug`: never log it.
#[derive(Clone, Default)]
pub struct AppConfig {
    pub files: BTreeMap<String, PathBuf>,
    /// Bytes by role.
    pub inline: BTreeMap<String, Vec<u8>>,
    pub env: Vec<(String, String)>,
}

/// One session event: the wire fields, and what stays in the backend.
#[derive(Clone, Default, PartialEq)]
pub struct HookEvent {
    pub data: AgentEvent,
    /// The payload held the prompt. The text itself is never kept.
    pub prompt_seen: bool,
    /// Mail marks found in the prompt.
    pub mail_refs: Vec<String>,
    /// A tool start that arms a self-wake, so the next turn end is not "finished".
    pub wakes: bool,
    pub needs_input: bool,
    /// The reading of a usage event.
    pub usage: Option<RateLimits>,
    /// The path a read request asks about.
    pub read_path: Option<PathBuf>,
}

/// A provider whose hook bodies the desktop decodes itself, so a runner can relay them.
pub trait HookCodec: Send + Sync {
    /// `None`: an event that is not tracked.
    fn decode_hook(&self, terminal_id: &str, body: &[u8]) -> Result<Option<HookEvent>, AgentError>;
    /// The reply that hands `text` to the agent for an answerable `event`.
    fn encode_answer(&self, event: &HookEvent, text: &str) -> Vec<u8>;
}

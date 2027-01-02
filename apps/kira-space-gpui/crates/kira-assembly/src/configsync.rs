//! Config sync and script definitions: what each reads of the other services.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kira_service::Clock;
use kira_svc_agent_texts::LlmPromptsService;
use kira_svc_agentcfg::service::AgentSettingsService;
use kira_svc_configsync::apply::Write;
use kira_svc_configsync::plan::Checks;
use kira_svc_configsync::{ConfigSyncService, Git, ReviewWindows};
use kira_svc_gitclient::{Discovery, GitLocator, UserRunner};
use kira_svc_gitcred::GitCredentialService;
use kira_svc_prompts::Windows as _;
use kira_svc_secrets::{Scope, rows};
use kira_svc_settings::SettingsService;
use kira_svc_store::Db;
use kira_svc_tabs::TabWindows as _;
use kira_svc_window::WindowService;

type BoxFuture = kira_service::BoxFuture<'static, ()>;

/// The agent module's own checks; no other module has one.
struct ModuleChecks {
    agent: Arc<AgentSettingsService>,
    db: Db,
}

impl Checks for ModuleChecks {
    fn validate(&self, module: &str, file: &str, text: &[u8]) -> Option<String> {
        if module != "agent" || file != "settings.yaml" {
            return None;
        }
        let store = self.agent.store()?;
        let text = String::from_utf8_lossy(text);
        store.check(&text).err().map(|problem| problem.message)
    }

    fn unset_secrets(&self, module: &str, names: &[String]) -> Vec<String> {
        if module != "agent" {
            return Vec::new();
        }
        let saved = self
            .db
            .blocking_read(|conn| rows::names(conn, Scope::AgentCredential, "agent"));
        match saved {
            Ok(saved) => names
                .iter()
                .filter(|name| !saved.contains(name))
                .cloned()
                .collect(),
            Err(error) => {
                tracing::warn!(scope = "config", error = %error.message, "sync: saved secrets");
                Vec::new()
            }
        }
    }
}

struct Reviews(Arc<WindowService>);

impl ReviewWindows for Reviews {
    fn focus(&self, key: String) -> kira_service::BoxFuture<'static, bool> {
        let open = self.0.registered(&key);
        let raised = open.then(|| self.0.raise(key));
        Box::pin(async move {
            if let Some(raised) = raised {
                raised.await;
            }
            open
        })
    }

    fn open(&self, key: String) -> BoxFuture {
        self.0.open_keyed(key)
    }

    fn close(&self, key: String) -> BoxFuture {
        let closed = self.0.close(key);
        Box::pin(async move {
            closed.await;
        })
    }
}

pub(crate) struct Parts<'a> {
    pub(crate) home: &'a Path,
    pub(crate) db: &'a Db,
    pub(crate) clock: &'a Arc<dyn Clock>,
    pub(crate) settings: &'a Arc<SettingsService>,
    pub(crate) agent: &'a Arc<AgentSettingsService>,
    pub(crate) credentials: Arc<GitCredentialService>,
    pub(crate) windows: &'a Arc<WindowService>,
    pub(crate) texts: &'a Arc<LlmPromptsService>,
    pub(crate) git: Box<dyn GitLocator>,
    pub(crate) write: Arc<dyn Write>,
}

pub(crate) fn config_sync(parts: Parts<'_>) -> Arc<ConfigSyncService> {
    let runner = Arc::new(UserRunner::new());
    let discovery = Discovery::new(parts.git, runner.clone(), parts.clock.clone());
    let settings = parts.settings.clone();
    let texts = parts.texts.clone();
    ConfigSyncService::new(kira_svc_configsync::Options {
        home: PathBuf::from(parts.home),
        git: Git {
            runner,
            discovery,
            configured: Box::new(move || settings.current().git.git_path.clone()),
        },
        credentials: parts.credentials,
        checks: Arc::new(ModuleChecks {
            agent: parts.agent.clone(),
            db: parts.db.clone(),
        }),
        // Repository files are not served from Rust yet, so module `repos` stays inert.
        repos: None,
        write: parts.write,
        windows: Arc::new(Reviews(parts.windows.clone())),
        // An apply may have written the prompt overrides.
        applied: Box::new(move || texts.reload()),
        start_delay: None,
    })
}

//! The seams the calls run on, the providers' files and the open previews.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kira_base::clock::Clock;
use kira_base::previews::{Previews, token};
use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PORT_FIX_CONTEXT_BODY, CORE_AGENT_PORT_FIX_SETTINGS_BODY,
};
use kira_process::run::Env;
use kira_svc_agentcfg::context::ContextStore;
use kira_svc_agentcfg::secrets::SecretStore;
use kira_svc_agentcfg::store::{ShellEnv, Store};
use kira_svc_agents::provider::Provider;
use kira_svc_agents::registry::Registry;
use kira_wire::agentcfg::View as SettingsView;
use kira_wire::agentctx::View as ContextView;
use kira_wire::agentport::{CancelArgs, PortFile, PortProvider};
use tokio_util::sync::CancellationToken;

use crate::error::PortError;
use crate::export::ExportPlan;
use crate::import::ImportPlan;
use crate::targets::{PROVIDERS, Targets};

pub struct Options {
    pub settings: Arc<Store>,
    pub context: Arc<ContextStore>,
    /// `None`: this program has no secret store.
    pub secrets: Option<Arc<dyn SecretStore>>,
    pub providers: Arc<Registry>,
    /// Asked first for a variable, then `environ`.
    pub shell: Box<dyn ShellEnv>,
    pub environ: Env,
    /// The user's home folder.
    pub home: PathBuf,
    pub clock: Arc<dyn Clock>,
}

/// A preview not applied yet. It holds decoded literals, so it is never printed and never leaves
/// the service.
pub enum Preview {
    Import(Box<ImportPlan>),
    Export(Box<ExportPlan>),
}

pub struct Port {
    pub(crate) options: Options,
    previews: Mutex<Previews<Preview>>,
}

impl Port {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            previews: Mutex::default(),
        }
    }

    /// The providers with an import and an export, and where their files are. Only stats.
    pub async fn list(&self, cancel: &CancellationToken) -> Vec<PortProvider> {
        let mut out = Vec::new();
        for id in PROVIDERS {
            let Some(provider) = self.options.providers.get(id) else {
                continue;
            };
            let Some(targets) = self.targets(cancel, id).await else {
                continue;
            };
            let files = targets
                .files
                .iter()
                .map(|target| PortFile {
                    role: target.role.to_owned(),
                    path: self.display(&target.path),
                    exists: target.exists(),
                })
                .collect();
            out.push(PortProvider {
                id: id.to_owned(),
                label: provider.label().to_owned(),
                files,
            });
        }
        out
    }

    /// The settings and context as shown, refused while either has a problem or cannot be edited.
    pub(crate) fn editable_views(&self) -> Result<(SettingsView, ContextView), PortError> {
        let settings = self.options.settings.view()?;
        let context = self.options.context.view();
        let refused = |text: &str| Err(PortError::BadRequest(text.to_owned()));
        if settings.problem.is_some() || !settings.editable {
            return refused(CORE_AGENT_PORT_FIX_SETTINGS_BODY.text());
        }
        if context.problem.is_some() || !context.editable {
            return refused(CORE_AGENT_PORT_FIX_CONTEXT_BODY.text());
        }
        Ok((settings, context))
    }

    /// The files and the provider of `id`; an id without both is refused.
    pub(crate) async fn known(
        &self,
        cancel: &CancellationToken,
        id: &str,
    ) -> Result<(Targets, Arc<dyn Provider>), PortError> {
        let unknown = || PortError::unknown_provider(id);
        let targets = self.targets(cancel, id).await.ok_or_else(unknown)?;
        let provider = self.options.providers.get(id).ok_or_else(unknown)?;
        Ok((targets, provider))
    }

    /// Drops a preview.
    pub fn cancel(&self, args: &CancelArgs) {
        lock(&self.previews).remove(&args.token);
    }

    /// Holds `preview` and gives the token its apply names.
    pub fn keep(&self, preview: Preview) -> Result<String, PortError> {
        let token = token().map_err(PortError::failed)?;
        let now = self.options.clock.now().timestamp();
        lock(&self.previews).add(token.clone(), now, preview);
        Ok(token)
    }

    /// The import preview of `token`, which is used up even when it is of the other kind.
    pub fn take_import(&self, token: &str) -> Result<Box<ImportPlan>, PortError> {
        match self.take(token) {
            Some(Preview::Import(plan)) => Ok(plan),
            _ => Err(PortError::expired()),
        }
    }

    /// As [`Self::take_import`], for an export.
    pub fn take_export(&self, token: &str) -> Result<Box<ExportPlan>, PortError> {
        match self.take(token) {
            Some(Preview::Export(plan)) => Ok(plan),
            _ => Err(PortError::expired()),
        }
    }

    fn take(&self, token: &str) -> Option<Preview> {
        let now = self.options.clock.now().timestamp();
        lock(&self.previews).take(token, now)
    }
}

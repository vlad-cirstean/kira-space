//! Continues a smart run that a restart cut off, or opens its conversation in a terminal.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use kira_agent_texts::Source;
use kira_agent_texts::registry::RUN_RESUME_LINE;
use kira_agent_texts::registry::records::ResumeVars;
use kira_base::ids::Prefix;
use kira_base::mask::MASK;
use kira_files::Service;
use kira_messages::messages::catalog::automations::SCRIPT_GONE_ERROR;
use kira_messages::messages::catalog::backend::{
    CORE_AGENT_PROVIDER_GONE_BODY, CORE_SCRIPT_RUN_CHANGED_SINCE_PREVIEW_BODY,
    CORE_SCRIPT_RUN_RESUME_COMMAND_NONE_BODY, CORE_SCRIPT_RUN_RUN_NOT_FOUND_BODY,
    CORE_SCRIPT_RUN_SESSION_ID_UNKNOWN_BODY,
};
use kira_messages::text::backend::{
    CoreScriptRunResumeMissingBody, CoreScriptRunResumeNotResumableBody,
};
use kira_process::run::Env;
use kira_svc_agentcfg::context::ContextStore;
use kira_svc_agentcfg::prepare::{Launch, Prepared};
use kira_svc_agentcfg::store::Store as AgentConfig;
use kira_svc_agents::error::{AgentError, ErrorKind as AgentErrorKind};
use kira_svc_agents::hermetic::isolation_name;
use kira_svc_agents::interactive::InteractiveSpec;
use kira_svc_agents::provider::{LaunchKind, Provider};
use kira_svc_agents::registry::Selector;
use kira_svc_scripts::model::{DIR_MODE_WORKTREE, KIND_SMART};
use kira_svc_scripts::params::TEXT;
use kira_wire::scriptruns::{ResumeLaunch, Run, RunArgs, Started};
use kira_wire::scripts::CustomScript;
use tokio_util::sync::CancellationToken;

use crate::error::{ErrorKind, RunError};
use crate::launches::{Bound, Launches};
use crate::model::{Planned, RunMode};
use crate::seams::{Replan, RunStore, Scripts};

/// The folder of the files an agent launch reads, under the app's data folder.
const RUN_DIR: &str = "automations-mcp";

/// A folder that is removed on drop.
struct Isolated(PathBuf);

impl Drop for Isolated {
    fn drop(&mut self) {
        if let Err(error) = Service::host().remove_all(&self.0) {
            tracing::warn!(scope = "scriptruns", err = %error, "resume: remove isolation folder");
        }
    }
}

/// What a terminal that continues a conversation starts with. Dropping it removes the launch's
/// files, so its holder keeps it while the terminal lives. No `Debug`: `env` can carry a secret.
pub struct AgentLaunch {
    pub env: Env,
    _prepared: Prepared,
    _isolated: Option<Isolated>,
}

pub struct Resume {
    pub store: Arc<dyn RunStore>,
    pub scripts: Arc<dyn Scripts>,
    pub replan: Arc<dyn Replan>,
    pub agents: Selector,
    pub texts: Arc<dyn Source + Send + Sync>,
    /// `None`: launches take no app settings.
    pub config: Option<Arc<AgentConfig>>,
    /// `None`: launches read no context.
    pub context: Option<Arc<ContextStore>>,
    pub launches: Arc<Launches<AgentLaunch>>,
    /// The `agent.hermetic` setting, read per launch.
    pub hermetic: Box<dyn Fn() -> bool + Send + Sync>,
    /// The base environment of an agent.
    pub environ: Vec<(OsString, OsString)>,
    /// The app's data folder.
    pub home: PathBuf,
    /// The app's name in texts.
    pub app: String,
    pub closing: CancellationToken,
}

impl Resume {
    /// Continues the smart run `id` in the background. A secret param takes the saved value, which
    /// may differ from the one typed then; without one the run cannot resume.
    pub async fn resume(&self, id: &str) -> Result<Started, RunError> {
        self.resume_shown(id, None).await
    }

    /// As [`Resume::resume`]; with `hash`, a plan other than the one shown is refused.
    pub(crate) async fn resume_shown(
        &self,
        id: &str,
        hash: Option<&str>,
    ) -> Result<Started, RunError> {
        let run = self.run(id)?;
        if run.kind != KIND_SMART || !run.resumable {
            return Err(self.not_resumable());
        }
        let provider = self.provider(&run.provider)?;
        let script = self.scripts.get(&run.script_id)?.ok_or_else(gone)?;
        let (args, mut names) = resume_args(&run, &script);
        let mode = RunMode {
            provider: provider.id().to_owned(),
            ..RunMode::default()
        };
        let mut planned = self.replan.plan(args, mode).await?;
        if hash.is_some_and(|hash| hash != planned.preview.hash) {
            return Err(RunError::new(
                ErrorKind::Conflict,
                CORE_SCRIPT_RUN_CHANGED_SINCE_PREVIEW_BODY.text(),
            ));
        }
        add_unique(&mut names, &planned.preview.missing);
        if !names.is_empty() {
            let names = names.join(", ");
            let text = CoreScriptRunResumeMissingBody { names: &names };
            return Err(RunError::bad_request(text.to_string()));
        }
        if !planned.preview.blocker.is_empty() {
            return Err(RunError::bad_request(planned.preview.blocker.clone()));
        }
        if planned.dir.mode == DIR_MODE_WORKTREE {
            self.replan.claim(&mut planned).await?;
        }
        self.start(id, planned).await
    }

    /// Takes the run's one resume and starts it; a launch that fails gives it back.
    async fn start(&self, id: &str, mut planned: Planned) -> Result<Started, RunError> {
        let Some(session) = self.store.take_resume(id)? else {
            return Err(self.not_resumable());
        };
        let vars = ResumeVars {
            app: self.app.clone(),
        };
        let line = RUN_RESUME_LINE.text(self.texts.as_ref(), &vars);
        planned.sent = format!("{line}\n\n{}", planned.preview.suffix);
        planned.resume.clone_from(&session);
        id.clone_into(&mut planned.resumed_from);
        let started = self.replan.start_resumed(planned).await;
        if started.is_err()
            && let Err(error) = self.store.restore_resume(id, &session)
        {
            tracing::warn!(scope = "scriptruns", run = id, err = %error, "restore resume");
        }
        started
    }

    /// The command that continues a smart run's conversation in a terminal, with a token when the
    /// terminal needs more than the command.
    pub async fn command(&self, id: &str) -> Result<ResumeLaunch, RunError> {
        let run = self.run(id)?;
        if run.kind != KIND_SMART {
            return Err(RunError::bad_request(
                CORE_SCRIPT_RUN_RESUME_COMMAND_NONE_BODY.text(),
            ));
        }
        if run.session_id.is_empty() {
            return Err(RunError::bad_request(
                CORE_SCRIPT_RUN_SESSION_ID_UNKNOWN_BODY.text(),
            ));
        }
        let provider = self.provider(&run.provider)?;
        let context_file = match &self.context {
            Some(context) => context
                .snapshot()
                .map_err(|error| RunError::internal(error.to_string()))?,
            None => None,
        };
        let stem = Prefix::Tui
            .mint()
            .map_err(|error| RunError::internal(error.to_string()))?;
        let prepared = self.prepare(&provider, &stem).await?;
        let hermetic = (self.hermetic)();
        let isolated = if hermetic {
            self.isolate(provider.as_ref(), &stem).await?
        } else {
            None
        };
        let spec = InteractiveSpec {
            session_id: run.session_id,
            resume: true,
            context_file,
            app: prepared.app.clone(),
            hermetic,
            isolation_dir: isolated.as_ref().map(|folder| folder.0.clone()),
            ..InteractiveSpec::default()
        };
        let launch = provider.interactive_command(&spec);
        let mut out = ResumeLaunch {
            command: launch.command,
            token: String::new(),
        };
        if !launch.env.is_empty() || prepared.app.is_some() || isolated.is_some() {
            let held = AgentLaunch {
                env: launch.env,
                _prepared: prepared,
                _isolated: isolated,
            };
            out.token = self
                .launches
                .put(Bound::Command(out.command.clone()), held)?;
        }
        Ok(out)
    }

    /// A failure names the unresolved reference, never a value.
    async fn prepare(
        &self,
        provider: &Arc<dyn Provider>,
        stem: &str,
    ) -> Result<Prepared, RunError> {
        let Some(config) = &self.config else {
            return Ok(Prepared::default());
        };
        let launch = Launch {
            provider: Arc::clone(provider),
            kind: LaunchKind::Interactive,
            dir: self.home.join(RUN_DIR),
            stem: stem.to_owned(),
        };
        config
            .prepare(&self.closing, &launch)
            .await
            .map_err(|error| RunError::bad_request(error.to_string()))
    }

    /// The folder that keeps a hermetic launch from the user's own config; `None` when the agent
    /// needs none.
    async fn isolate(
        &self,
        provider: &dyn Provider,
        stem: &str,
    ) -> Result<Option<Isolated>, RunError> {
        let Some(isolator) = provider.isolator() else {
            return Ok(None);
        };
        let dir = self.home.join(RUN_DIR).join(isolation_name(stem));
        Service::host_private()
            .mkdir_all(&dir)
            .map_err(|error| RunError::internal(error.to_string()))?;
        let isolated = Isolated(dir);
        isolator
            .isolate(&self.closing, &isolated.0, &self.environ)
            .await
            .map_err(|error| RunError::internal(error.to_string()))?;
        Ok(Some(isolated))
    }

    fn run(&self, id: &str) -> Result<Run, RunError> {
        self.store.get(id)?.ok_or_else(not_found)
    }

    /// The provider a stored conversation ran under.
    fn provider(&self, id: &str) -> Result<Arc<dyn Provider>, RunError> {
        self.agents.of(id).map_err(provider_error)
    }

    fn not_resumable(&self) -> RunError {
        let text = CoreScriptRunResumeNotResumableBody { app: &self.app };
        RunError::bad_request(text.to_string())
    }
}

pub(crate) fn provider_error(error: AgentError) -> RunError {
    if error.kind == AgentErrorKind::Gone {
        RunError::new(ErrorKind::Conflict, CORE_AGENT_PROVIDER_GONE_BODY.text())
    } else {
        RunError::internal(error.to_string())
    }
}

pub(crate) fn not_found() -> RunError {
    RunError::new(
        ErrorKind::NotFound,
        CORE_SCRIPT_RUN_RUN_NOT_FOUND_BODY.text(),
    )
}

pub(crate) fn gone() -> RunError {
    RunError::new(ErrorKind::NotFound, SCRIPT_GONE_ERROR.text())
}

/// The arguments of a run, rebuilt from what it recorded. A secret is left out when the script has
/// a saved value, and named when it has none.
pub(crate) fn resume_args(run: &Run, script: &CustomScript) -> (RunArgs, Vec<String>) {
    let mut params = BTreeMap::new();
    let mut secrets = Vec::new();
    for recorded in &run.params {
        let name = &recorded.name;
        let Some(param) = script.params.iter().find(|param| param.name == *name) else {
            continue;
        };
        if param.secret && script.saved_secrets.contains(name) {
            continue;
        }
        if param.secret || recorded.value == MASK {
            secrets.push(name.clone());
        } else if !recorded.value.is_empty() {
            let values = if param.r#type == TEXT {
                vec![recorded.value.clone()]
            } else {
                recorded.value.split('\n').map(str::to_owned).collect()
            };
            params.insert(name.clone(), values);
        }
    }
    let args = RunArgs {
        script_id: run.script_id.clone(),
        task_id: run.task_id.clone(),
        branch_id: run.branch_id.clone(),
        params,
        ..RunArgs::default()
    };
    (args, secrets)
}

/// Appends the names not yet there.
pub(crate) fn add_unique(names: &mut Vec<String>, more: &[String]) {
    for name in more {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
}

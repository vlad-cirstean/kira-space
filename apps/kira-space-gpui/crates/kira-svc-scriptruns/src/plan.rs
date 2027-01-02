//! Resolves a run without starting anything: params, folder, environment, blockers and the preview.
//! Secret values go into [`Planned`] only.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kira_agent_texts::Source;
use kira_base::script_vars;
use kira_messages::messages::catalog::automations::SCRIPT_GONE_ERROR;
use kira_messages::text::backend::CoreScriptRunSavedSecretUnreadableBody;
use kira_svc_agentcfg::servers::ServerSource;
use kira_svc_agents::provider::Provider;
use kira_svc_agents::registry::Selector;
use kira_svc_scripts::env_binding::EnvSource;
use kira_svc_scripts::model::KIND_SMART;
use kira_svc_scripts::rows::ParamSecrets;
use kira_svc_scripts::{params, smart, work_dir};
use kira_wire::Secret;
use kira_wire::scriptruns::{EnvVar, Preview, RunArgs, RunParam, Trigger};
use kira_wire::scripts::{CustomScript, Dir, Smart};
use tokio_util::sync::CancellationToken;

use crate::error::{ErrorKind, RunError};
use crate::model::{Planned, RunMode, Secrets};
use crate::seams::{Scripts, Tasks};
use crate::{environment, hash, smart_plan, task_vars};

/// What planning reads.
pub struct Planner {
    pub scripts: Arc<dyn Scripts>,
    pub saved: Arc<dyn ParamSecrets>,
    /// `None`: runs read no environment.
    pub environment: Option<Arc<dyn EnvSource>>,
    /// `None`: a program without a task board.
    pub tasks: Option<Arc<dyn Tasks>>,
    pub agents: Selector,
    pub servers: Arc<ServerSource>,
    pub texts: Arc<dyn Source + Send + Sync>,
    /// How many smart runs are going now.
    pub smart_running: Box<dyn Fn() -> usize + Send + Sync>,
    /// The app's data folder.
    pub home: PathBuf,
    /// Ends a wait on the agent's server list when the program closes.
    pub closing: CancellationToken,
}

/// A plan while its parts are added. The folder's blocker stays on `dir`, which a task's worktree
/// replaces; every other blocker is kept here, first one first.
pub(crate) struct Draft {
    pub(crate) preview: Preview,
    pub(crate) dir: Dir,
    pub(crate) env: Vec<(String, Secret)>,
    pub(crate) secrets: Vec<Secret>,
    /// The values a prompt gets; no secret among them.
    pub(crate) rendered: BTreeMap<String, String>,
    blockers: Vec<String>,
}

impl Draft {
    fn new(kind: &str, dir: Dir) -> Self {
        Self {
            preview: Preview {
                kind: kind.to_owned(),
                ..Preview::default()
            },
            dir,
            env: Vec::new(),
            secrets: Vec::new(),
            rendered: BTreeMap::new(),
            blockers: Vec::new(),
        }
    }

    pub(crate) fn block(&mut self, why: impl Into<String>) {
        let why = why.into();
        if !why.is_empty() {
            self.blockers.push(why);
        }
    }

    pub(crate) fn blocked(&self) -> bool {
        !self.dir.blocker.is_empty() || !self.blockers.is_empty()
    }

    /// Adds a variable to the preview and, with its value, to the child's environment. A secret's
    /// value reaches the environment and the masker only.
    pub(crate) fn variable(&mut self, shown: EnvVar, value: &str) {
        self.env
            .push((shown.name.clone(), Secret(value.to_owned())));
        if shown.secret {
            self.secrets.push(Secret(value.to_owned()));
        }
        self.preview.env.push(EnvVar {
            value: if shown.secret {
                String::new()
            } else {
                value.to_owned()
            },
            ..shown
        });
    }
}

/// What the dialog typed plus the saved values of the secrets it left blank.
struct Filled {
    given: BTreeMap<String, Vec<String>>,
    saved: HashSet<String>,
    /// Why a saved value could not be used.
    issue: String,
}

impl Planner {
    pub async fn plan(&self, args: RunArgs, mode: RunMode) -> Result<Planned, RunError> {
        let script = self.script(&args.script_id)?;
        let filled = self.fill_saved(&script, &args.params)?;
        let values =
            params::values(&script.params, &filled.given).map_err(RunError::bad_request)?;
        let dir = work_dir::resolve(
            &script.dir_mode,
            &script.working_dir,
            &script.id,
            &self.home,
        );
        let mut draft = Draft::new(&script.kind, dir);
        draft.preview.missing = values.missing;
        draft.preview.secret_issue = filled.issue;
        environment::apply(self.environment.as_deref(), &script, &mut draft).await;

        let mut recorded = Vec::with_capacity(values.values.len());
        for value in values.values {
            let shown = EnvVar {
                name: script_vars::param_env(&value.name),
                secret: value.secret,
                from_var: value.name.clone(),
                saved: value.secret && filled.saved.contains(&value.name),
                ..EnvVar::default()
            };
            draft.variable(shown, &value.env);
            recorded.push(RunParam {
                value: if value.secret {
                    kira_base::mask::MASK.to_owned()
                } else {
                    value.env
                },
                name: value.name.clone(),
            });
            if !value.secret {
                draft.rendered.insert(value.name, value.rendered);
            }
        }

        let mut out = Resolved::default();
        if script.kind == KIND_SMART {
            let Some(smart) = script.smart.clone() else {
                return Err(RunError::internal("a smart script without its settings"));
            };
            out = smart_plan::apply(self, &script, smart, &args, &mode, &mut draft).await?;
        } else {
            draft.preview.command.clone_from(&script.command);
            task_vars::apply(
                self.tasks.as_ref(),
                &script,
                &args,
                &script.command,
                &mode,
                &mut draft,
            )?;
        }

        let Draft {
            mut preview,
            dir,
            env,
            secrets,
            blockers,
            ..
        } = draft;
        preview.blocker = if dir.blocker.is_empty() {
            blockers.into_iter().next().unwrap_or_default()
        } else {
            dir.blocker.clone()
        };
        preview.dir = dir.clone();
        preview.hash = hash::plan_hash(&preview, &out.sent);
        Ok(Planned {
            script,
            dir,
            params: recorded,
            env,
            secrets: Secrets::new(secrets),
            sent: out.sent,
            smart: out.smart,
            mcp: preview.mcp_servers.clone(),
            preview,
            claim: None,
            args,
            mode,
            trigger: Trigger::default(),
            resume: String::new(),
            resumed_from: String::new(),
            provider: out
                .agent
                .as_ref()
                .map_or_else(String::new, |agent| agent.id().to_owned()),
            agent: out.agent,
            timeout: out.timeout,
            timeout_text: out.timeout_text,
        })
    }

    fn script(&self, id: &str) -> Result<CustomScript, RunError> {
        self.scripts
            .get(id)?
            .ok_or_else(|| RunError::new(ErrorKind::NotFound, SCRIPT_GONE_ERROR.text()))
    }

    fn fill_saved(
        &self,
        script: &CustomScript,
        typed: &BTreeMap<String, Vec<String>>,
    ) -> Result<Filled, RunError> {
        let mut filled = Filled {
            given: typed.clone(),
            saved: HashSet::new(),
            issue: String::new(),
        };
        let wanted: Vec<String> = script
            .params
            .iter()
            .filter(|param| {
                let typed = typed.get(&param.name).and_then(|values| values.first());
                param.secret
                    && script.saved_secrets.contains(&param.name)
                    && typed.is_none_or(String::is_empty)
            })
            .map(|param| param.name.clone())
            .collect();
        if wanted.is_empty() {
            return Ok(filled);
        }
        let mut stored = self.saved.values(&script.id)?;
        let mut unreadable = Vec::new();
        let mut detail = String::new();
        for name in wanted {
            if let Some(value) = stored.values.remove(&name) {
                filled.given.insert(name.clone(), vec![value.0]);
                filled.saved.insert(name);
            } else if let Some(why) = stored.unreadable.remove(&name) {
                unreadable.push(name);
                detail = why;
            }
        }
        if !unreadable.is_empty() {
            let names = unreadable.join(", ");
            let text = CoreScriptRunSavedSecretUnreadableBody {
                names: &names,
                detail: &detail,
            };
            filled.issue = text.to_string();
        }
        Ok(filled)
    }
}

/// What a smart script adds to a plan; empty for a normal one.
#[derive(Default)]
pub(crate) struct Resolved {
    pub(crate) sent: String,
    pub(crate) smart: Smart,
    pub(crate) agent: Option<Arc<dyn Provider>>,
    pub(crate) timeout: Duration,
    pub(crate) timeout_text: String,
}

impl Resolved {
    pub(crate) fn new(smart: Smart, agent: Arc<dyn Provider>, sent: String) -> Self {
        Self {
            sent,
            agent: Some(agent),
            timeout: smart::timeout(&smart),
            timeout_text: smart.timeout.clone(),
            smart,
        }
    }
}

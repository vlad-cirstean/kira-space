#![cfg(test)]

#[path = "support/scripts.rs"]
mod scripts;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::{self, BoxFuture};
use kira_agent_texts::Defaults;
use kira_base::mask::MASK;
use kira_svc_agentcfg::servers::{CliServers, ServerSource};
use kira_svc_agentmcp::tools::SpaceTools;
use kira_svc_agents::claude::Claude;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::lookup::{LoginShell, Lookup};
use kira_svc_agents::provider::Provider;
use kira_svc_agents::registry::{Registry, Selector};
use kira_svc_scriptruns::model::{Claim, Planned, RunMode};
use kira_svc_scriptruns::plan::Planner;
use kira_svc_scriptruns::seams::{TaskContext, Tasks};
use kira_svc_scripts::env_binding::{EnvSource, RunEnv, RunEnvVar};
use kira_svc_scripts::model::StoreError;
use kira_svc_scripts::rows::{ParamSecrets, SecretValues};
use kira_wire::Secret;
use kira_wire::harness::UserServer;
use kira_wire::scriptruns::{BranchChoice, RunArgs, TaskChoice};
use kira_wire::scripts::{CustomScript, Param, Smart};
use kira_wire::secrets::Status;
use tokio_util::sync::CancellationToken;

const MARKER: &str = "marker-7f3a";

struct Saved(Mutex<String>);

impl ParamSecrets for Saved {
    fn status(&self) -> Status {
        Status::default()
    }

    fn names(&self) -> Result<HashMap<String, Vec<String>>, StoreError> {
        Ok(HashMap::new())
    }

    fn values(&self, _id: &str) -> Result<SecretValues, StoreError> {
        let value = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(SecretValues {
            values: BTreeMap::from([("token".to_owned(), Secret(value.clone()))]),
            unreadable: BTreeMap::new(),
        })
    }

    fn set(&self, _: &str, _: &[String], _: &[(String, Secret)]) -> Result<(), StoreError> {
        Ok(())
    }

    fn prune(&self, _: &str, _: &[String]) -> Result<(), StoreError> {
        Ok(())
    }
}

/// Answers every binding with one secret, or fails.
struct Environment {
    fails: bool,
}

impl EnvSource for Environment {
    fn read<'a>(&'a self, _: &'a str, _: bool) -> BoxFuture<'a, Result<RunEnv, StoreError>> {
        let answer = if self.fails {
            Err(StoreError::from("the environment is gone"))
        } else {
            Ok(RunEnv {
                name: "dev".to_owned(),
                vars: vec![RunEnvVar {
                    name: "API_KEY".to_owned(),
                    value: format!("{MARKER}-env"),
                    secret: true,
                }],
                has_secret: true,
                ..RunEnv::default()
            })
        };
        Box::pin(future::ready(answer))
    }
}

struct Board;

impl Tasks for Board {
    fn tasks(&self) -> Result<Vec<TaskChoice>, StoreError> {
        Ok(Vec::new())
    }

    fn context(&self, task_id: &str, _: &str) -> Result<TaskContext, StoreError> {
        let branch = BranchChoice {
            id: "b1".to_owned(),
            label: "feature".to_owned(),
            ..BranchChoice::default()
        };
        Ok(TaskContext {
            task_id: task_id.to_owned(),
            vars: BTreeMap::from([("task".to_owned(), "Fix it".to_owned())]),
            branches: vec![branch.clone()],
            branch: Some(branch),
            worktree: "/tmp/wt".to_owned(),
            ..TaskContext::default()
        })
    }

    fn claim<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> BoxFuture<'a, Result<Claim, StoreError>> {
        Box::pin(future::ready(Ok(Claim::new(|| {}))))
    }

    fn busy(&self, _: &str) -> String {
        String::new()
    }

    fn tools(&self) -> Arc<dyn SpaceTools> {
        unreachable!("planning gives no grant")
    }
}

struct NoServers;

impl CliServers for NoServers {
    fn list<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: &'a dyn Provider,
        _: &'a Path,
    ) -> BoxFuture<'a, Result<Vec<UserServer>, AgentError>> {
        Box::pin(future::ready(Ok(Vec::new())))
    }

    fn presence<'a>(
        &'a self,
        _: &'a CancellationToken,
        _: &'a dyn Provider,
        _: &'a Path,
        _: &'a [String],
        _: bool,
    ) -> BoxFuture<'a, Result<Option<Vec<UserServer>>, AgentError>> {
        Box::pin(future::ready(Ok(Some(Vec::new()))))
    }
}

fn script(kind: &str) -> CustomScript {
    CustomScript {
        id: "s1".to_owned(),
        name: "Deploy".to_owned(),
        command: "echo {task} {token}".to_owned(),
        kind: kind.to_owned(),
        environment: "dev".to_owned(),
        params: vec![Param {
            name: "token".to_owned(),
            r#type: "text".to_owned(),
            secret: true,
            ..Param::default()
        }],
        saved_secrets: vec!["token".to_owned()],
        smart: (kind == "smart").then(|| Smart {
            model: "sonnet".to_owned(),
            timeout: "15m".to_owned(),
            ..Smart::default()
        }),
        use_ade_dir: true,
        ..CustomScript::default()
    }
}

fn planner(script: CustomScript, saved: &str, fails: bool) -> Planner {
    let lookup = Lookup::new(Arc::new(Default::default), Arc::new(LoginShell));
    let claude = Claude::new(Arc::new(lookup), Vec::new());
    let registry = Registry::new(vec![Arc::new(claude)]);
    let scripts = scripts::MemScripts(Mutex::new(vec![script]));
    Planner {
        scripts: Arc::new(scripts),
        saved: Arc::new(Saved(Mutex::new(saved.to_owned()))),
        environment: Some(Arc::new(Environment { fails })),
        tasks: Some(Arc::new(Board)),
        agents: Selector::new(Arc::new(registry), Arc::new(String::new)),
        servers: Arc::new(ServerSource {
            store: None,
            hermetic: None,
            cli: Arc::new(NoServers),
        }),
        texts: Arc::new(Defaults),
        smart_running: Box::new(|| 0),
        home: PathBuf::from("/nonexistent"),
        closing: CancellationToken::new(),
    }
}

async fn plan(planner: &Planner, task: &str) -> Planned {
    let args = RunArgs {
        script_id: "s1".to_owned(),
        task_id: task.to_owned(),
        ..RunArgs::default()
    };
    match planner.plan(args, RunMode::default()).await {
        Ok(planned) => planned,
        Err(error) => panic!("plan failed: {error}"),
    }
}

#[tokio::test]
async fn secret_values_stay_out_of_the_preview_and_the_hash() {
    for kind in ["script", "smart"] {
        let first = plan(&planner(script(kind), MARKER, false), "t1").await;
        let preview = format!("{:?} {:?}", first.preview, first.params);
        assert!(!preview.contains(MARKER), "{kind}: {preview}");
        assert!(!first.sent.contains(MARKER), "{kind}");
        assert!(
            first.params.iter().any(|param| param.value == MASK),
            "{kind}"
        );
        assert_eq!(
            first
                .env
                .iter()
                .filter(|(_, v)| v.0.contains(MARKER))
                .count(),
            2,
            "{kind}: both values reach the child"
        );
        assert_eq!(first.secrets.masker().mask(MARKER), MASK, "{kind}");

        let other = plan(&planner(script(kind), "another-value", false), "t1").await;
        assert_eq!(first.preview.hash, other.preview.hash, "{kind}");
        let moved = plan(&planner(script(kind), MARKER, false), "t2").await;
        assert_ne!(first.preview.hash, moved.preview.hash, "{kind}");
    }
}

#[tokio::test]
async fn a_worktree_replaces_the_folder_but_keeps_a_failed_binding() {
    let mut fixed = script("script");
    fixed.dir_mode = "fixed".to_owned();
    fixed.working_dir = "/nonexistent/folder".to_owned();

    let without_task = plan(&planner(fixed.clone(), MARKER, true), "").await;
    assert_eq!(
        without_task.preview.blocker,
        without_task.preview.dir.blocker
    );
    assert!(!without_task.preview.blocker.is_empty());

    let on_task = plan(&planner(fixed, MARKER, true), "t1").await;
    assert_eq!(on_task.dir.path, "/tmp/wt");
    assert_eq!(on_task.preview.blocker, "the environment is gone");
}

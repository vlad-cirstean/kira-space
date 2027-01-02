#![cfg(test)]

#[path = "support/agents.rs"]
mod agents;
#[path = "support/planning.rs"]
mod planning;
#[path = "support/scripts.rs"]
mod scripts;
#[path = "support/servers.rs"]
mod servers;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use futures_util::future::{self, BoxFuture};
use kira_base::mask::MASK;
use kira_svc_agentmcp::tools::SpaceTools;
use kira_svc_scriptruns::model::{Claim, Planned, RunMode};
use kira_svc_scriptruns::plan::Planner;
use kira_svc_scriptruns::seams::{TaskContext, Tasks};
use kira_svc_scripts::env_binding::{EnvSource, RunEnv, RunEnvVar};
use kira_svc_scripts::model::StoreError;
use kira_wire::scriptruns::{BranchChoice, RunArgs, TaskChoice};
use kira_wire::scripts::{CustomScript, Smart};

const MARKER: &str = "marker-7f3a";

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

fn script(kind: &str) -> CustomScript {
    CustomScript {
        environment: "dev".to_owned(),
        smart: (kind == "smart").then(|| Smart {
            model: "sonnet".to_owned(),
            timeout: "15m".to_owned(),
            ..Smart::default()
        }),
        use_ade_dir: true,
        ..planning::secret_script(kind, "echo {task} {token}")
    }
}

fn planner(script: CustomScript, saved: &str, fails: bool) -> Planner {
    let scripts = scripts::MemScripts(Mutex::new(vec![script]));
    let board: Arc<dyn Tasks> = Arc::new(Board);
    Planner {
        environment: Some(Arc::new(Environment { fails })),
        ..planning::planner(Arc::new(scripts), Some(board), saved)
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

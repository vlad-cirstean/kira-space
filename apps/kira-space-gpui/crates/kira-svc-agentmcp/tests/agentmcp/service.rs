//! The server as a service: its grants outlive a restart in the app's database.

use std::sync::Arc;

use kira_agent_texts::Defaults;
use kira_service::{Service, testkit};
use kira_svc_agentmcp::service::{AgentToolsService, Config};
use kira_svc_agents::registry::Registry;
use kira_svc_store::Db;
use kira_svc_store::steps::KIRA;
use tempfile::TempDir;

use crate::support::{FakeSpace, claude, grant};

fn service(home: &TempDir) -> Arc<AgentToolsService> {
    Arc::new(AgentToolsService::new(Config {
        home: home.path().to_owned(),
        db: Db::open(&home.path().join("kira.db"), KIRA).unwrap(),
        providers: Arc::new(Registry::new(vec![claude()])),
        texts: Arc::new(Defaults),
        space: Some(Arc::new(FakeSpace::default())),
        orchestrator: None,
        on_finish: None,
        on_call: None,
    }))
}

#[test]
fn a_runner_grant_is_restored_by_the_next_start() {
    let home = TempDir::new().unwrap();
    let first = service(&home);
    let (backend, _) = testkit::start(vec![first.clone() as Arc<dyn Service>]).unwrap();
    let runner = grant(|g| {
        g.run_id = "run-1".into();
        g.session_id = "sess-1".into();
        g.runner_port = 4242;
    });
    let held = first.server().register(runner).unwrap();
    backend.shutdown();
    drop(held);

    let second = service(&home);
    let (backend, _) = testkit::start(vec![second.clone() as Arc<dyn Service>]).unwrap();
    let restored = second.server().restore("sess-1").unwrap();
    let runs: Vec<&str> = restored.grants().map(|g| g.run_id.as_str()).collect();
    assert_eq!(runs, ["run-1"]);
    restored.release();
    let again = second.server().restore("sess-1").unwrap();
    assert_eq!(again.grants().count(), 0);
    backend.shutdown();
}

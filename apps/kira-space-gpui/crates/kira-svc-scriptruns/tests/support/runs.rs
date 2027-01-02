//! What driving a run takes, over the in-memory doubles and no MCP server.

use std::path::Path;
use std::sync::Arc;

use kira_base::clock::SystemClock;
use kira_svc_agents::registry::Selector;
use kira_svc_scriptruns::live::{Journal, Live, Runs};
use kira_svc_scriptruns::seams::{Masks, RunnerPlace, Scripts, Tasks, Tools};

#[path = "agents.rs"]
pub(crate) mod agents;
#[path = "masks.rs"]
pub(crate) mod masks;
#[path = "scripts.rs"]
pub(crate) mod scripts;
#[path = "servers.rs"]
pub(crate) mod servers;
#[path = "store.rs"]
pub(crate) mod store;
#[path = "told.rs"]
pub(crate) mod told;
#[path = "tools.rs"]
pub(crate) mod tools;

use store::MemStore;
use told::Recorder;

pub(crate) struct Parts {
    pub(crate) store: Arc<MemStore>,
    pub(crate) told: Arc<Recorder>,
    pub(crate) scripts: Arc<dyn Scripts>,
    pub(crate) tools: Arc<dyn Tools>,
    pub(crate) masks: Option<Arc<dyn Masks>>,
    pub(crate) runner: Option<Arc<dyn RunnerPlace>>,
    pub(crate) tasks: Option<Arc<dyn Tasks>>,
    pub(crate) agents: Selector,
    pub(crate) stores_grants: bool,
    /// The `PATH` of the runs' environment.
    pub(crate) path: String,
}

impl Parts {
    /// Empty stores, no saved script, no mask store and no runner.
    pub(crate) fn new() -> Self {
        Self {
            store: Arc::default(),
            told: Arc::default(),
            scripts: Arc::new(scripts::MemScripts::default()),
            tools: Arc::new(tools::FakeTools::default()),
            masks: None,
            runner: None,
            tasks: None,
            agents: agents::selector(),
            stores_grants: false,
            path: "/usr/bin:/bin".to_owned(),
        }
    }
}

/// What a test reads back, over a temporary data folder that lasts as long as this does.
pub(crate) struct Built {
    pub(crate) runs: Arc<Runs>,
    pub(crate) store: Arc<MemStore>,
    pub(crate) told: Arc<Recorder>,
    _dir: tempfile::TempDir,
}

pub(crate) fn build(parts: Parts) -> Built {
    let dir = tempfile::tempdir().expect("temp dir");
    let (store, told) = (parts.store.clone(), parts.told.clone());
    let runs = runs(parts, dir.path());
    Built {
        runs,
        store,
        told,
        _dir: dir,
    }
}

/// `environ` has no `SHELL`, so a script runs under `/bin/sh`.
fn runs(parts: Parts, home: &Path) -> Arc<Runs> {
    Arc::new(Runs {
        journal: Journal {
            store: parts.store,
            told: parts.told,
            live: Arc::new(Live::default()),
        },
        scripts: parts.scripts,
        masks: parts.masks,
        runner: parts.runner,
        tasks: parts.tasks,
        tools: parts.tools,
        stores_grants: parts.stores_grants,
        agents: parts.agents,
        servers: servers::servers(),
        settings: None,
        context_file: None,
        hermetic: None,
        clock: Arc::new(SystemClock),
        app: "Space".to_owned(),
        home: home.to_owned(),
        environ: vec![("PATH".into(), parts.path.into())],
        schedule_limit: None,
        smart_limit: None,
    })
}

//! What driving a run takes, over the in-memory doubles and no MCP server.

use std::path::Path;
use std::sync::Arc;

use futures_util::future::{self, BoxFuture};
use kira_base::clock::SystemClock;
use kira_svc_agentcfg::servers::{CliServers, ServerSource};
use kira_svc_agents::claude::Claude;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::lookup::{LoginShell, Lookup};
use kira_svc_agents::provider::Provider;
use kira_svc_agents::registry::{Registry, Selector};
use kira_svc_scriptruns::live::{Journal, Live, Runs};
use kira_svc_scriptruns::seams::{Masks, RunnerPlace, Scripts, Tools};
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;

use crate::store::MemStore;
use crate::told::Recorder;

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

pub(crate) struct Parts {
    pub(crate) store: Arc<MemStore>,
    pub(crate) told: Arc<Recorder>,
    pub(crate) scripts: Arc<dyn Scripts>,
    pub(crate) tools: Arc<dyn Tools>,
    pub(crate) masks: Option<Arc<dyn Masks>>,
    pub(crate) runner: Option<Arc<dyn RunnerPlace>>,
}

/// `environ` has no `SHELL`, so a script runs under `/bin/sh`.
pub(crate) fn runs(parts: Parts, home: &Path) -> Arc<Runs> {
    let lookup = Lookup::new(Arc::new(Default::default), Arc::new(LoginShell));
    let claude = Claude::new(Arc::new(lookup), Vec::new());
    let registry = Registry::new(vec![Arc::new(claude)]);
    Arc::new(Runs {
        journal: Journal {
            store: parts.store,
            told: parts.told,
            live: Arc::new(Live::default()),
        },
        scripts: parts.scripts,
        masks: parts.masks,
        runner: parts.runner,
        tasks: None,
        tools: parts.tools,
        stores_grants: false,
        agents: Selector::new(Arc::new(registry), Arc::new(String::new)),
        servers: Arc::new(ServerSource {
            store: None,
            hermetic: None,
            cli: Arc::new(NoServers),
        }),
        settings: None,
        context_file: None,
        hermetic: None,
        clock: Arc::new(SystemClock),
        app: "Space".to_owned(),
        home: home.to_owned(),
        environ: vec![("PATH".into(), "/usr/bin:/bin".into())],
        schedule_limit: None,
        smart_limit: None,
    })
}

//! One agent and no MCP server of the user's.

use std::path::Path;
use std::sync::Arc;

use futures_util::future::{self, BoxFuture};
use kira_svc_agentcfg::servers::{CliServers, ServerSource};
use kira_svc_agents::claude::Claude;
use kira_svc_agents::error::AgentError;
use kira_svc_agents::lookup::{LoginShell, Lookup};
use kira_svc_agents::provider::Provider;
use kira_svc_agents::registry::{Registry, Selector};
use kira_wire::harness::UserServer;
use tokio_util::sync::CancellationToken;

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

pub(crate) fn selector() -> Selector {
    let lookup = Lookup::new(Arc::new(Default::default), Arc::new(LoginShell));
    let claude = Claude::new(Arc::new(lookup), Vec::new());
    let registry = Registry::new(vec![Arc::new(claude)]);
    Selector::new(Arc::new(registry), Arc::new(String::new))
}

pub(crate) fn servers() -> Arc<ServerSource> {
    Arc::new(ServerSource {
        store: None,
        hermetic: None,
        cli: Arc::new(NoServers),
    })
}

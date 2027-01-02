//! No MCP server of the user's.

use std::path::Path;
use std::sync::Arc;

use futures_util::future::{self, BoxFuture};
use kira_svc_agentcfg::servers::{CliServers, ServerSource};
use kira_svc_agents::error::AgentError;
use kira_svc_agents::provider::Provider;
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

pub(crate) fn servers() -> Arc<ServerSource> {
    Arc::new(ServerSource {
        store: None,
        hermetic: None,
        cli: Arc::new(NoServers),
    })
}

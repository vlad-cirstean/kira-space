//! What the options document sets of the agent providers.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_assembly::{AgentSeams, InstallOverride, OUTCOME_INSTALL_FAILED};
use kira_service::Ctx;
use kira_wire::Json;
use kira_wire::door::{InstallResult, InstallServer};

use crate::late_host::LateHost;
use crate::options::Document;

const INSTALL: &str = "test.mcpInstaller.install";

/// A test program probes the system paths of its document only, and no system path of OpenCode.
pub(crate) fn seams(document: &Document, host: &LateHost) -> AgentSeams {
    let claude = &document.agents.claude_system_paths;
    AgentSeams {
        claude_system_paths: Some(claude.iter().map(PathBuf::from).collect()),
        opencode_system_paths: Some(Vec::new()),
        list_ttl: document
            .limits
            .mcp_list_ttl_ms
            .map(|ms| Duration::from_millis(u64::try_from(ms).unwrap_or(0))),
        installer: document
            .host_seams
            .mcp_installer
            .then(|| Arc::new(HostInstaller(host.clone())) as Arc<dyn InstallOverride>),
    }
}

/// Hands an install to the desktop end, so a test never registers a server with a real CLI.
struct HostInstaller(LateHost);

impl InstallOverride for HostInstaller {
    fn install(&self, ctx: Ctx, server: InstallServer) -> BoxFuture<'static, InstallResult> {
        let host = self.0.clone();
        Box::pin(async move {
            let answer = ctx.blocking(move || {
                let args: Json = serde_json::to_value(server).map_err(|e| e.to_string())?;
                let result = host.get().call_raw(INSTALL, args);
                let result = result.map_err(|error| error.message)?;
                serde_json::from_value::<InstallResult>(result).map_err(|e| e.to_string())
            });
            let answered = match answer.await {
                Ok(answered) => answered,
                Err(error) => Err(error.message),
            };
            answered.unwrap_or_else(|detail| InstallResult {
                outcome: OUTCOME_INSTALL_FAILED.to_owned(),
                detail,
                ..InstallResult::default()
            })
        })
    }
}

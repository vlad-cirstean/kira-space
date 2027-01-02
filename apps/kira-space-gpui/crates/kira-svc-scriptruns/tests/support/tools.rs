//! An MCP server that opens no port.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use kira_svc_agentmcp::Grant;
use kira_svc_scriptruns::seams::{HeldGrant, Tools};
use kira_svc_scripts::model::StoreError;

/// The run ids of the live grants.
type Live = Arc<Mutex<Vec<String>>>;

struct FakeGrant {
    run_id: String,
    config: Option<PathBuf>,
    live: Live,
}

impl HeldGrant for FakeGrant {
    fn config_path(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    fn release(self: Box<Self>) {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.retain(|held| *held != self.run_id);
    }
}

#[derive(Default)]
pub(crate) struct FakeTools {
    pub(crate) port: Option<u16>,
    pub(crate) live: Live,
}

impl FakeTools {
    fn held(&self, run_id: &str, config: Option<PathBuf>) -> Box<dyn HeldGrant> {
        Box::new(FakeGrant {
            run_id: run_id.to_owned(),
            config,
            live: Arc::clone(&self.live),
        })
    }
}

impl Tools for FakeTools {
    fn port(&self) -> Option<u16> {
        self.port
    }

    fn grant(&self, grant: Grant) -> Result<Box<dyn HeldGrant>, StoreError> {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.push(grant.run_id.clone());
        drop(live);
        let config = PathBuf::from(format!("{}.mcp.json", grant.run_id));
        Ok(self.held(&grant.run_id, Some(config)))
    }

    fn restore(&self, run_id: &str) -> Result<Box<dyn HeldGrant>, StoreError> {
        Ok(self.held(run_id, None))
    }
}

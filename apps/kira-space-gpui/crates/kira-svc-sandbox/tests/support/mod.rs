//! What both test files build their runtimes with.

use std::path::Path;
use std::sync::Arc;

use kira_svc_agents::claude::Claude;
use kira_svc_agents::lookup::{Environ, LoginShell, Lookup};
use kira_svc_agents::sandbox::Sandboxed;
use kira_svc_sandbox::runtime::Runtime;

pub(crate) fn lookup() -> Arc<Lookup> {
    let environ: Environ = Arc::new(Vec::new);
    Arc::new(Lookup::new(environ, Arc::new(LoginShell)))
}

pub(crate) fn claude() -> Arc<dyn Sandboxed> {
    Arc::new(Claude::new(lookup(), Vec::new()))
}

/// The runtime of `agent` on `home`, with its binary at `bin` when that is known.
pub(crate) fn runtime(agent: Arc<dyn Sandboxed>, home: &str, bin: &str) -> Runtime {
    Runtime {
        home: home.to_owned(),
        agent: agent.sandbox_needs(Path::new(home), (!bin.is_empty()).then_some(Path::new(bin))),
        provider: Some(agent),
        ..Runtime::default()
    }
}

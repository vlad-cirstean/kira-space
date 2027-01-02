//! A registry of one agent.

use std::sync::Arc;

use kira_svc_agents::claude::Claude;
use kira_svc_agents::lookup::{Environ, LoginShell, Lookup};
use kira_svc_agents::registry::{Registry, Selector};

pub(crate) fn selector() -> Selector {
    over(Arc::new(Default::default))
}

/// A registry of Claude alone, looked up in `environ`.
pub(crate) fn over(environ: Environ) -> Selector {
    let lookup = Lookup::new(environ, Arc::new(LoginShell));
    let claude = Claude::new(Arc::new(lookup), Vec::new());
    let registry = Registry::new(vec![Arc::new(claude)]);
    Selector::new(Arc::new(registry), Arc::new(String::new))
}

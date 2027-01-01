//! The desktop end for what is built before serving begins: services and seams of this program
//! that call the client's `test.*` methods.

use std::sync::{Arc, OnceLock};

use kira_backend::RemoteHost;

/// Clones are one handle.
#[derive(Clone, Default)]
pub(crate) struct LateHost(Arc<OnceLock<RemoteHost>>);

impl LateHost {
    pub(crate) fn bind(&self, host: RemoteHost) {
        // Serving begins once.
        self.0.set(host).ok();
    }

    /// Blocks until serving began.
    pub(crate) fn get(&self) -> &RemoteHost {
        self.0.wait()
    }
}

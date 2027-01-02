//! What another area keeps per open repository, such as change requests and review state.

use std::any::Any;
use std::sync::Arc;

use kira_service::BoxFuture;

use crate::entry::RepoEntry;

pub trait EntryExtension: Send + Sync {
    /// Called once per entry. Keep a `Weak`: an `Arc` would keep a closed entry alive.
    fn attach(&self, entry: &Arc<RepoEntry>) -> Box<dyn Attached>;

    /// The registry closed.
    fn closed(&self) {}
}

/// `Any`, so its extension reads it back with [`RepoEntry::attached`].
pub trait Attached: Any + Send + Sync {
    /// Before subscribers hear of it. Must not block.
    fn refs_changed(&self) {}

    fn stop(&self) -> BoxFuture<'_, ()>;
}

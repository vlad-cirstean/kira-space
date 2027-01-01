//! What the hook endpoint needs of the sessions. The session manager implements it.

use futures_util::future::BoxFuture;

/// Why a hook did not reach the journal.
#[derive(Debug, PartialEq, Eq)]
pub enum HookError {
    NoSession,
    Exited,
    /// Over `kira_runner_proto::payload::MAX_HOOK_BODY`.
    TooLarge,
    /// The journal refused the record, or did not get it to disk.
    Journal,
}

/// Called with the record's number before the record is visible to any reader, and so before the
/// desktop can reply to it. It runs on the journal's thread and must not block.
pub type OnSeq = Box<dyn FnOnce(u64) + Send>;

/// The terminal id is the session id.
pub trait HookSink: Send + Sync + 'static {
    fn exists(&self, terminal: &str) -> bool;

    /// Appends the hook and returns its number once the record is on disk. `on_seq` may have run
    /// also when this fails: the record was published and its sync failed.
    fn append_hook(
        &self,
        terminal: &str,
        body: Vec<u8>,
        on_seq: Option<OnSeq>,
    ) -> BoxFuture<'_, Result<u64, HookError>>;
}

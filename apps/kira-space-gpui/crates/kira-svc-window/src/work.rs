//! What other services tell the window service about: work a quit would end, and what they hold
//! for a window that closes.

use kira_service::BoxFuture;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkKind {
    Agent,
    Run,
    Script,
    Other,
}

/// One piece of live work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Work {
    pub kind: WorkKind,
    /// "Keep running" can leave it running.
    pub keepable: bool,
}

/// A source of live work. Each ask has a time limit.
pub trait LiveWork: Send + Sync + 'static {
    fn live(&self) -> BoxFuture<'static, Vec<Work>>;

    /// "Stop all" of the quit prompt.
    fn stop_all(&self) -> BoxFuture<'static, ()>;
}

/// Told once for each closing window, before its tabs are dropped.
pub trait WindowClosed: Send + Sync + 'static {
    fn window_closed(&self, key: &str);
}

/// Told when the machine wakes from sleep.
pub trait SystemWoke: Send + Sync + 'static {
    fn system_woke(&self);
}

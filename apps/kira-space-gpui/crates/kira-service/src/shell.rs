//! What a backend that owns windows hears from the app. At most one service provides it.

use futures_util::future::BoxFuture;
use kira_wire::hostcall::{CloseAnswer, OsEvent, WindowState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuitAnswer {
    Proceed,
    /// Something keeps the app open; a later quit asks again.
    Held,
}

/// Reports arrive one at a time, in order. The methods that answer later give a future.
pub trait Shell: Send + Sync + 'static {
    fn window(&self, state: WindowState);

    fn os(&self, event: OsEvent);

    fn close(&self, key: String) -> BoxFuture<'static, CloseAnswer>;

    fn quit(&self) -> BoxFuture<'static, QuitAnswer>;
}

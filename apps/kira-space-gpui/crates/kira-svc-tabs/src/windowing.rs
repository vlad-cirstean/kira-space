//! What a tab move needs of the windows, which the window service answers.

use kira_service::BoxFuture;
use kira_wire::appstorage::{WindowBounds, WindowRecord};
use kira_wire::bridge::TabDrop;

/// Where a dragged tab was let go.
#[derive(Debug, PartialEq)]
pub enum DropAt {
    Source,
    Window(String),
    /// Outside every window: a new one goes there.
    Outside(WindowBounds),
}

pub trait TabWindows: Send + Sync {
    /// The live windows that are restored on a start, in stored order.
    fn real(&self) -> Vec<String>;
    /// Window positions are known, so a tab can be dragged out.
    fn drag_out(&self) -> bool;
    fn drop_at(&self, source: &str, drop: &TabDrop) -> DropAt;
    /// Shows the window of a stored row.
    fn open(&self, record: WindowRecord) -> BoxFuture<'static, ()>;
    fn raise(&self, key: String) -> BoxFuture<'static, ()>;
    /// False when there is no such window.
    fn close(&self, key: String) -> BoxFuture<'static, bool>;
}

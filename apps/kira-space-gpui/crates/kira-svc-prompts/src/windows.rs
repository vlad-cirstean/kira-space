//! What the router asks of the window service.

use kira_service::BoxFuture;

/// The router calls [`registered`](Windows::registered), [`main`](Windows::main) and
/// [`focused`](Windows::focused) under its own lock, so none of them may call the router or wait
/// for a lock held by someone who does.
pub trait Windows: Send + Sync + 'static {
    fn registered(&self, key: &str) -> bool;

    /// The lowest-order real window, none when none is open.
    fn main(&self) -> Option<String>;

    fn focused(&self, key: &str) -> bool;

    fn focus(&self, key: &str);

    /// Opens a window when none is, and gives its key.
    fn reopen(&self) -> BoxFuture<'static, Option<String>>;
}

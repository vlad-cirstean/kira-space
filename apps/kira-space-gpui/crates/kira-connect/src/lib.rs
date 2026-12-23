//! Connections: the project tree and the connection dialogs.

use kira_core::slices::Slice;

pub struct ConnectSlice;

impl Slice for ConnectSlice {
    fn name(&self) -> &'static str {
        "connect"
    }
}

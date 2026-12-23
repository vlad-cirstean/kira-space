//! The window's chrome, settings, approvals, restore and operations.

// Window.
mod window;

// Settings, approvals, restore, operations.

use kira_core::slices::Slice;

pub struct ShellSlice;

impl Slice for ShellSlice {
    fn name(&self) -> &'static str {
        "shell"
    }
}

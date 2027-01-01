//! This CLI's hooks.

use crate::hooks::HookHost;

/// `None` until this provider has hooks.
pub(super) fn host() -> Option<&'static dyn HookHost> {
    None
}

//! The folder that keeps a hermetic launch away from the user's own config.

use std::ffi::OsString;
use std::path::Path;

use crate::error::AgentError;

/// Every isolation folder matches this, so a sweep finds the ones left behind.
pub const ISOLATION_GLOB: &str = "*-iso";

/// The isolation folder of the launch `stem`.
pub fn isolation_name(stem: &str) -> String {
    format!("{stem}-iso")
}

pub trait Isolator: Send + Sync {
    /// Fills the empty Kira-owned `dir` for one launch; `environ` is its base environment.
    fn isolate(&self, dir: &Path, environ: &[(OsString, OsString)]) -> Result<(), AgentError>;
}

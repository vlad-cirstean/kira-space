//! What runs before a window shows.

use gpui::{App, Task};

/// The web app's two groups of start-up work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootPhase {
    /// Needed before the window mounts. A failure shows the boot error.
    BeforeMount,
    /// May fail alone; the failure is logged.
    Optional,
}

/// The work of a step. It can run again, for Retry.
pub type BootRun = Box<dyn Fn(&mut App) -> Task<anyhow::Result<()>>>;

/// One piece of start-up work.
pub struct BootStep {
    /// Names it in the log.
    pub name: &'static str,
    pub phase: BootPhase,
    pub run: BootRun,
}

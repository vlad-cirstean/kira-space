//! What ran before an engine restart: the snapshot, how an observation changes it, the order
//! containers start again in, and the tracker that watches, stores and restores.

mod actions;
mod order;
mod reconcile;
mod sql;
mod store;
mod tracker;

pub use order::{HEALTH_WAIT, depends_on, order, wait_dependencies};
pub use reconcile::{build_state, item_statuses, rebuild_tracking, reconcile};
pub use tracker::{BootProbe, Tracker, Watched, bridge_probe};

use std::time::Duration;

pub const PRUNE_AFTER: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// An unchanged snapshot is saved this often, so that pruning keys on last seen.
const TOUCH_EVERY: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tracking {
    #[default]
    Tracking,
    Pending,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub image: String,
    pub compose_project: String,
    pub compose_service: String,
    /// The raw `com.docker.compose.depends_on` label.
    pub depends_on: String,
    pub restart_policy: String,
    /// Milliseconds.
    pub added_at: i64,
    /// 0 while it ran at the last tick.
    pub stopped_seen_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub engine_id: String,
    /// `context` and `host` are for display.
    pub context: String,
    pub host: String,
    /// The default bridge network's id; empty when the engine has none.
    pub boot_id: String,
    pub boot_at: i64,
    pub state: Tracking,
    pub detected_at: i64,
    pub updated_at: i64,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, Default)]
pub struct Observed {
    pub id: String,
    pub name: String,
    pub image: String,
    pub running: bool,
    /// Owned by an orchestrator or a tool.
    pub excluded: bool,
    pub project: String,
    pub service: String,
    pub depends_on: String,
    /// `policy` and `auto_remove` are known only for an inspected container.
    pub policy: String,
    pub auto_remove: bool,
    /// Read only after an outage of an engine without a bridge.
    pub finished_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Observation {
    pub engine_id: String,
    pub context: String,
    pub host: String,
    pub boot_id: String,
    pub boot_at: i64,
    pub containers: Vec<Observed>,
    /// 0 when the engine answered without a break.
    pub unreachable_since: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub tick: Duration,
    /// How long a stopped container stays in the snapshot.
    pub grace: Duration,
    /// How long a restart policy gets to start its own containers.
    pub policy_wait: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            tick: Duration::from_secs(15),
            grace: Duration::from_secs(30),
            policy_wait: Duration::from_secs(60),
        }
    }
}

/// Origins whose containers something else brings back.
pub fn excluded_origin(origin: &str) -> bool {
    matches!(
        origin,
        "testcontainers" | "buildx" | "kind" | "kubernetes" | "swarm"
    )
}

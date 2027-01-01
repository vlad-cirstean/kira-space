//! The words of an operation record and what starts one.

/// Categories. An open set.
pub mod category {
    pub const GIT: &str = "git";
    pub const DB: &str = "db";
    /// One agent exec call; the kind is the binary.
    pub const EXEC: &str = "exec";
}

/// Modules that originate an operation.
pub mod module {
    pub const GIT: &str = "git";
    pub const ADE: &str = "ade";
    pub const FILES: &str = "files";
    pub const APP: &str = "app";
    pub const DB: &str = "database";
    pub const EXEC: &str = "exec";
}

/// Who asked for the operation.
pub mod trigger {
    pub const USER: &str = "user";
    pub const MCP: &str = "mcp";
    pub const AUTO: &str = "auto";
}

pub mod status {
    pub const RUNNING: &str = "running";
    pub const OK: &str = "ok";
    pub const ERROR: &str = "error";
    pub const CANCELLED: &str = "cancelled";
}

/// Where work came from. Empty `module` and `trigger` mean the app on its own.
#[derive(Clone, Debug, Default)]
pub struct Origin {
    pub module: String,
    pub trigger: String,
    pub label: String,
    pub task_id: String,
    /// Forces every operation under it into the background lane.
    pub background: bool,
}

/// What identifies the operation being started.
#[derive(Clone, Debug, Default)]
pub struct Meta {
    /// Empty means git.
    pub category: String,
    pub kind: String,
    pub repo_root: String,
    pub repo_name: String,
    /// Empty means the origin's label.
    pub source: String,
    pub subject: String,
    /// A high-volume read the panel hides by default.
    pub background: bool,
}

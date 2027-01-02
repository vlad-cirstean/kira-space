//! What a repository reads of the user's settings. The owner of the settings implements it.

use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct AppGit {
    pub protected_branches: Vec<String>,
    pub auto_fetch_minutes: i64,
}

#[derive(Clone, Debug, Default)]
pub struct RepoGit {
    /// Empty or `auto` leaves the choice to git's configuration.
    pub pull_strategy: String,
}

/// Read on every use: a stale protected-branch list is a safety bug.
pub trait GitSettings: Send + Sync {
    fn app(&self) -> AppGit;

    /// The defaults when the repository's settings cannot be read.
    fn repo(&self, root: &Path) -> RepoGit;
}

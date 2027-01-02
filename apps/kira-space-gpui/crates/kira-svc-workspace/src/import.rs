//! Identifying a folder with git and storing it.

use std::fmt;
use std::path::Path;

use kira_base::{ids, time};
use kira_service::Ctx;
use kira_svc_gitclient::{Call, Runner, identify};
use kira_wire::model::CodeRepo;

use crate::repos::{RepoStore, StoreError};

#[derive(Debug)]
pub enum ImportError {
    /// Git's text.
    NotRepo(String),
    Bare,
    LinkedWorktree(String),
    /// The stored row, unless a concurrent import stored it first.
    AlreadyImported {
        name: String,
        existing: Option<Box<CodeRepo>>,
    },
    Store(StoreError),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRepo(why) => write!(f, "not a git repository: {why}"),
            Self::Bare => f.write_str("a bare repository has no worktree to browse"),
            Self::LinkedWorktree(root) => write!(f, "{root} is a linked worktree"),
            Self::AlreadyImported { name, .. } => write!(f, "{name} is already imported"),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ImportError {}

#[derive(Clone, Copy, Debug, Default)]
pub struct ImportOptions {
    /// A folder scan takes main checkouts only.
    pub reject_linked_worktree: bool,
    /// Stores the new row hidden.
    pub hidden: bool,
}

/// Stores the checkout `path` is in.
///
/// # Errors
///
/// For a folder that is no repository, a bare one, a linked worktree when asked and a checkout
/// already stored.
pub async fn import(
    ctx: &Ctx,
    store: &RepoStore,
    call: &Call,
    runner: &dyn Runner,
    git: &Path,
    path: &Path,
    options: ImportOptions,
) -> Result<CodeRepo, ImportError> {
    let found = identify(call, runner, git, path)
        .await
        .map_err(|error| ImportError::NotRepo(error.to_string()))?;
    let summary = found.summary;
    if summary.is_bare {
        return Err(ImportError::Bare);
    }
    if options.reject_linked_worktree && summary.is_linked_worktree {
        return Err(ImportError::LinkedWorktree(summary.root));
    }
    let stored = store.list(ctx).await.map_err(ImportError::Store)?;
    if let Some(row) = stored
        .into_iter()
        .find(|row| row.repo_id == summary.repo_id)
    {
        return Err(ImportError::AlreadyImported {
            name: row.name.clone(),
            existing: Some(Box::new(row)),
        });
    }
    let name = Path::new(&summary.root)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| summary.root.clone());
    let record = CodeRepo {
        id: ids::new_id(),
        name: name.clone(),
        root: summary.root,
        repo_id: summary.repo_id,
        created_at: time::iso(ctx.clock().now().timestamp()),
        hidden: options.hidden,
        ..CodeRepo::default()
    };
    store
        .create(ctx, record)
        .await
        .map_err(|error| match error {
            StoreError::Exists => ImportError::AlreadyImported {
                name,
                existing: None,
            },
            other => ImportError::Store(other),
        })
}

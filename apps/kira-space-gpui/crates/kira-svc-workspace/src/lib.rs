//! The imported repositories: their list, and reading, comparing, saving and searching their
//! files. Also the system file dialogs.

#![forbid(unsafe_code)]

mod dialogs;
mod diff;
mod edit;
mod import;
mod language;
mod list;
mod read;
mod repos;
mod search_run;
mod service;
mod sessions;
mod sql;

pub use dialogs::FilesService;
pub use diff::{DiffGate, read_diff};
pub use edit::{EditError, git_pointer, read_for_edit, write_file};
pub use import::{ImportError, ImportOptions, import};
pub use list::{DirListing, list_dir, status};
pub use read::{MAX_READ_BYTES, read_file, read_file_if};
pub use repos::{RepoStore, StoreError};
pub use search_run::start_search;
pub use service::{CodeWorkspaceService, Deps};
pub use sessions::{Session, SessionClosed, Workspaces};

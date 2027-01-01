//! Every read, write, copy and listing of a file goes through a [`Service`]. Rules:
//!
//! 1. Names. Rooted: relative slash path, no `..` segment. `Contain` cleans the name first and an
//!    absolute or `..` name escapes; `Refuse` requires it clean. Host-wide: absolute. Untrusted
//!    names (agent, UI, import archive, shared config repo) always go through a rooted service.
//! 2. `Contain`. The resolved path must stay under the resolved root; a dangling symlink on the
//!    path escapes; a missing tail resolves through its deepest existing parent. The call runs on
//!    the resolved name through the root handle, so a link swapped in after the check cannot
//!    escape. Remove, rename, lstat and copy act on a leaf link itself.
//! 3. `Refuse`. Every component is checked; a symlink is unsafe. Reads open without following and
//!    fail unless the file before and after the open is the same.
//! 4. `plain_only`. A hard link or special file is unsafe on stat, read and write; listings
//!    report it through `Info::refused` and never read it.
//! 5. Atomic write. Hidden temp file in the target folder, fsync, rename, then fsync of the
//!    folder; a folder fsync failure returns the error but the content is in place. Parents are
//!    created first. `if_version` is compared before the write, so a racing writer still wins.
//!    `exclusive` links the temp file to the name, so a racing writer is never replaced.
//! 6. Modes. Files 0644, folders 0755; private 0600 and 0700. `Perm::Static` ignores the umask
//!    and tightens a looser file, `Perm::Keep` copies the existing mode.
//! 7. Caps. `max` 0 means the policy's, else 64 MiB. A file over the cap, or growing past it
//!    while read, is too large. A walk past `max_files` fails with the first entries reported.
//! 8. Errors name the operation and the name as the caller wrote it. Removing a missing name is
//!    no error.
//! 9. Rename. Same service only; target parents are created; both folders are fsynced.
//!    `no_replace` checks then renames (that race is documented, not closed).
//! 10. Copy. Folders, files and symlinks (kept as links) with source modes, through `<to>.tmp`,
//!     verified (type, size, content, link target), then renamed.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::error::{FileError, Kind};
use fsys::Meta;

mod copy;
mod fsys;
mod list;
mod path;
mod read;
mod remove;
mod write;

pub(crate) use path::clean;
pub use path::valid_name;
pub use write::{Pending, TempDir, TempFile};

const DEFAULT_MAX_READ: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Symlinks {
    /// Follow links that stay inside the root.
    #[default]
    Contain,
    Refuse,
}

#[derive(Clone, Debug, Default)]
pub struct Policy {
    /// `None` is host-wide: absolute names.
    pub root: Option<PathBuf>,
    /// Rooted only.
    pub symlinks: Symlinks,
    /// Refuse hard-linked and special files.
    pub plain_only: bool,
    pub private: bool,
    /// 0 is the default cap.
    pub max_read: u64,
    /// The root must exist already; [`Service::new`] fails instead of creating it.
    pub existing: bool,
}

/// A [`Policy`] and, for a rooted one, the resolved root. Holds no file descriptor: a rooted call
/// opens the root itself.
#[derive(Clone, Debug)]
pub struct Service {
    policy: Policy,
    root: Option<PathBuf>,
}

impl Service {
    pub fn host() -> Self {
        Self {
            policy: Policy::default(),
            root: None,
        }
    }

    pub fn host_private() -> Self {
        Self {
            policy: Policy {
                private: true,
                ..Policy::default()
            },
            root: None,
        }
    }

    /// A rooted policy creates the root and resolves the root's own symlinks once.
    pub fn new(policy: Policy) -> Result<Self, FileError> {
        let Some(root) = policy.root.clone() else {
            return Ok(Self { policy, root: None });
        };
        let mut service = Self { policy, root: None };
        if !service.policy.existing {
            fsys::Fsys::Host
                .mkdir_all(&root, service.dir_perm())
                .map_err(|e| FileError::io("mkdir", &root, e).wrap("fileservice: create root"))?;
        }
        let real = std::fs::canonicalize(&root)
            .map_err(|e| FileError::io("lstat", &root, e).wrap("fileservice: resolve root"))?;
        service.root = Some(real);
        Ok(service)
    }

    /// The resolved root; `None` for a host-wide service.
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    fn dir_perm(&self) -> u32 {
        if self.policy.private { 0o700 } else { 0o755 }
    }

    fn file_perm(&self) -> u32 {
        if self.policy.private { 0o600 } else { 0o644 }
    }

    fn max_read(&self, max: u64) -> u64 {
        match (max, self.policy.max_read) {
            (0, 0) => DEFAULT_MAX_READ,
            (0, own) => own,
            (max, _) => max,
        }
    }

    /// Whether a leaf link is followed on the way to a file.
    fn follows(&self) -> bool {
        self.root.is_none() || self.policy.symlinks == Symlinks::Contain
    }

    fn refusal(&self, meta: &Meta) -> Option<&'static str> {
        if !self.policy.plain_only && self.policy.symlinks != Symlinks::Refuse {
            return None;
        }
        if meta.kind() == FileKind::Symlink {
            return Some("symlink");
        }
        if meta.kind() == FileKind::Dir || !self.policy.plain_only {
            return None;
        }
        if meta.kind() != FileKind::File {
            return Some("special file");
        }
        (meta.nlink > 1).then_some("hard link")
    }

    fn info_of(&self, meta: &Meta) -> Info {
        Info {
            size: meta.len,
            mode: meta.mode & 0o7777,
            modified: meta.modified,
            kind: meta.kind(),
            version: Version::of(meta),
            refused: self.refusal(meta),
        }
    }
}

impl FileError {
    fn wrap(self, context: &str) -> Self {
        let text = format!("{context}: {self}");
        self.retold(text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    File,
    Dir,
    Symlink,
    Other,
}

/// `<size>-<mtime ns>` of a file; the empty one stands for "must be absent".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Version(String);

impl Version {
    pub fn absent() -> Self {
        Self::default()
    }

    fn of(meta: &Meta) -> Self {
        Self(format!("{}-{}", meta.len, meta.mtime_ns))
    }
}

impl From<String> for Version {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug)]
pub struct Info {
    pub size: u64,
    /// Permission bits.
    pub mode: u32,
    pub modified: SystemTime,
    pub kind: FileKind,
    pub version: Version,
    /// Why the entry is unusable: `symlink`, `hard link` or `special file`.
    pub refused: Option<&'static str>,
}

impl Info {
    pub fn is_dir(&self) -> bool {
        self.kind == FileKind::Dir
    }
}

/// `name` is the base name (`read_dir`) or the slash path under the walked folder (`walk`).
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: OsString,
    pub info: Info,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Perm {
    /// The given mode, less the umask.
    #[default]
    Default,
    /// The given mode exactly.
    Static,
    /// The existing file's mode; the given one for a new file.
    Keep,
}

#[derive(Clone, Debug, Default)]
pub struct WriteOptions {
    /// `None` is the policy's mode.
    pub mode: Option<u32>,
    pub perm: Perm,
    /// `None` writes whatever is there.
    pub if_version: Option<Version>,
    /// Create only if absent.
    pub exclusive: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RenameOptions {
    pub no_replace: bool,
}

#[derive(Default)]
pub struct WalkOptions<'a> {
    /// Deepest listed path in segments; a folder at the limit is listed, not entered; 0 is none.
    pub max_depth: usize,
    /// 0 is none.
    pub max_files: usize,
    /// Gets the slash path under the walked folder.
    pub skip_dir: Option<&'a dyn Fn(&Path) -> bool>,
    /// Skip a subfolder whose listing is denied; the walked folder still fails.
    pub skip_unreadable: bool,
}

/// What a walk does after an entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flow {
    #[default]
    Continue,
    /// Do not enter this folder; for a file, leave the rest of its folder.
    SkipDir,
    SkipAll,
}

fn not_found(op: &'static str, path: &Path) -> FileError {
    FileError::policy(Kind::NotFound, "").at(op, path).plain()
}

#[cfg(test)]
mod tests;

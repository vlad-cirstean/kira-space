//! Which folders are watched and which events delivered. Owned by the watcher's thread.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization as _;

use super::source::Folders;
use super::{Event, Op, SkipDir, WatchError};

/// Cleaned and NFC: the spelling every comparison and every reported path uses. A name that is not
/// UTF-8 keeps its bytes.
fn clean(path: &Path) -> PathBuf {
    let bytes = crate::service::clean(path.as_os_str().as_bytes());
    match String::from_utf8(bytes) {
        Ok(text) => PathBuf::from(text.nfc().collect::<String>()),
        Err(e) => PathBuf::from(OsString::from_vec(e.into_bytes())),
    }
}

fn lexical(path: &Path) -> PathBuf {
    PathBuf::from(OsString::from_vec(crate::service::clean(
        path.as_os_str().as_bytes(),
    )))
}

struct Root {
    /// The caller's spelling, clean.
    caller: PathBuf,
    /// Links resolved, clean: the matching spelling.
    key: PathBuf,
    /// Links resolved, not normalised: what the system knows the folder as.
    disk: PathBuf,
}

struct Verdict {
    watched: bool,
    disk: PathBuf,
}

pub(super) struct Scope {
    roots: Vec<Root>,
    max_depth: Option<usize>,
    skip: Option<SkipDir>,
    /// Match root prefixes whatever the case (default macOS volumes).
    fold: bool,
    decided: HashMap<PathBuf, Verdict>,
}

/// What `path` adds to `root`, when `root` holds it.
fn under(path: &Path, root: &Path, fold: bool) -> Option<PathBuf> {
    let path = path.as_os_str().as_bytes();
    let root = root.as_os_str().as_bytes();
    let head = path.get(..root.len())?;
    if head != root && (!fold || !equal_fold(head, root)) {
        return None;
    }
    let rest = &path[root.len()..];
    let rest = match rest.first() {
        None => rest,
        Some(_) if root.ends_with(b"/") => rest,
        Some(&b'/') => &rest[1..],
        Some(_) => return None,
    };
    Some(PathBuf::from(OsString::from_vec(rest.to_vec())))
}

fn equal_fold(a: &[u8], b: &[u8]) -> bool {
    match (std::str::from_utf8(a), std::str::from_utf8(b)) {
        (Ok(a), Ok(b)) => a.to_lowercase() == b.to_lowercase(),
        _ => a.eq_ignore_ascii_case(b),
    }
}

/// `root` joined with `rest`, with no separator left at the end for an empty one.
fn join(root: &Path, rest: &Path) -> PathBuf {
    if rest.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(rest)
    }
}

impl Scope {
    pub(super) fn new(
        roots: &[PathBuf],
        max_depth: Option<usize>,
        skip: Option<SkipDir>,
    ) -> Result<Self, WatchError> {
        if roots.is_empty() {
            return Err(WatchError {
                text: "fswatch: no roots".to_owned(),
                not_found: false,
            });
        }
        let mut scope = Self {
            roots: Vec::new(),
            max_depth,
            skip,
            fold: cfg!(target_os = "macos"),
            decided: HashMap::new(),
        };
        let mut seen = HashSet::new();
        for root in roots {
            let meta = std::fs::metadata(root).map_err(|e| WatchError {
                text: format!("fswatch: root {}: {e}", root.display()),
                not_found: e.kind() == std::io::ErrorKind::NotFound,
            })?;
            if !meta.is_dir() {
                return Err(WatchError {
                    text: format!("fswatch: root {} is not a directory", root.display()),
                    not_found: false,
                });
            }
            let disk = std::fs::canonicalize(root).unwrap_or_else(|_| lexical(root));
            let key = clean(&disk);
            if seen.insert(key.clone()) {
                scope.roots.push(Root {
                    caller: clean(root),
                    key,
                    disk,
                });
            }
        }
        Ok(scope)
    }

    /// The roots no other root holds.
    pub(super) fn top_roots(&self) -> Vec<PathBuf> {
        self.roots
            .iter()
            .enumerate()
            .filter(|(i, root)| {
                !self
                    .roots
                    .iter()
                    .enumerate()
                    .any(|(j, other)| *i != j && under(&root.key, &other.key, false).is_some())
            })
            .map(|(_, root)| root.disk.clone())
            .collect()
    }

    /// The deepest root holding `key`.
    fn locate(&self, key: &Path, fold: bool) -> Option<(usize, PathBuf)> {
        let mut found: Option<(usize, PathBuf)> = None;
        for (i, root) in self.roots.iter().enumerate() {
            if let Some(rest) = under(key, &root.key, fold)
                && found.as_ref().is_none_or(|(best, _)| {
                    root.key.as_os_str().len() > self.roots[*best].key.as_os_str().len()
                })
            {
                found = Some((i, rest));
            }
        }
        found
    }

    fn is_root(&self, key: &Path) -> bool {
        self.roots
            .iter()
            .any(|root| root.key.as_os_str() == key.as_os_str())
    }

    /// Decides a folder once and adds it on a yes; `disk` is the same folder as `key`.
    fn watched(&mut self, key: &Path, disk: &Path, folders: &mut dyn Folders) -> bool {
        let Some((i, rest)) = self.locate(key, false) else {
            return false;
        };
        if rest.as_os_str().is_empty() {
            return true;
        }
        if self
            .max_depth
            .is_some_and(|max| rest.components().count() > max)
        {
            return false;
        }
        if let Some(verdict) = self.decided.get(key) {
            return verdict.watched;
        }
        let (Some(parent_key), Some(parent_disk)) = (key.parent(), disk.parent()) else {
            return false;
        };
        let mut yes = self.watched(parent_key, parent_disk, folders);
        if yes
            && let Some(skip) = &self.skip
            && skip(&join(&self.roots[i].caller, &rest))
        {
            yes = false;
        }
        if yes
            && let Err(e) = folders.add(disk)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(scope = "fswatch", dir = %disk.display(), error = %e, "watch directory");
        }
        self.decided.insert(
            key.to_path_buf(),
            Verdict {
                watched: yes,
                disk: disk.to_path_buf(),
            },
        );
        yes
    }

    fn watch_tree(&mut self, key: &Path, disk: &Path, folders: &mut dyn Folders) {
        if !self.watched(key, disk, folders) {
            return;
        }
        let Ok(entries) = std::fs::read_dir(disk) else {
            return;
        };
        let mut names: Vec<OsString> = entries
            .filter_map(Result::ok)
            // False for a link: links are never followed.
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.file_name())
            .collect();
        names.sort();
        for name in names {
            let child = match name.to_str() {
                Some(text) => key.join(text.nfc().collect::<String>()),
                None => key.join(&name),
            };
            // A nested root walks itself.
            if !self.is_root(&child) {
                self.watch_tree(&child, &disk.join(&name), folders);
            }
        }
    }

    pub(super) fn walk_all(&mut self, folders: &mut dyn Folders) -> Result<(), WatchError> {
        let roots: Vec<_> = self
            .roots
            .iter()
            .map(|root| (root.caller.clone(), root.key.clone(), root.disk.clone()))
            .collect();
        for (caller, key, disk) in roots {
            folders.add(&disk).map_err(|e| WatchError {
                text: format!("fswatch: watch {}: {e}", caller.display()),
                not_found: e.kind() == std::io::ErrorKind::NotFound,
            })?;
            self.watch_tree(&key, &disk, folders);
        }
        Ok(())
    }

    pub(super) fn rescan(&mut self, folders: &mut dyn Folders) {
        self.decided.clear();
        if let Err(e) = self.walk_all(folders)
            && !e.is_not_found()
        {
            tracing::warn!(scope = "fswatch", error = %e, "rescan");
        }
    }

    /// Drops the verdicts of a subtree. A creation keeps the watches: its folder is fresh or
    /// walked already, and removing a live watch would lose events before it is added again.
    fn forget(&mut self, key: &Path, unwatch: bool, folders: &mut dyn Folders) {
        if !self.decided.contains_key(key) && !self.is_root(key) {
            return;
        }
        let gone: Vec<PathBuf> = self
            .decided
            .keys()
            .filter(|known| known.starts_with(key))
            .cloned()
            .collect();
        for known in gone {
            if let Some(verdict) = self.decided.remove(&known)
                && verdict.watched
                && unwatch
            {
                folders.remove(&verdict.disk);
            }
        }
    }

    /// Applies the scope to one event: re-roots it, keeps verdicts current and filters.
    pub(super) fn admit(
        &mut self,
        path: &Path,
        op: Op,
        dir: bool,
        folders: &mut dyn Folders,
    ) -> Option<Event> {
        let disk = lexical(path);
        let key = clean(path);
        let (i, rest) = self
            .locate(&key, false)
            .or_else(|| self.fold.then(|| self.locate(&key, true)).flatten())?;
        let caller = join(&self.roots[i].caller, &rest);
        let key = join(&self.roots[i].key, &rest);
        if op.has(Op::CREATE | Op::REMOVE | Op::RENAME) {
            // A stale verdict must not outlive a folder that was replaced.
            self.forget(&key, op.has(Op::REMOVE | Op::RENAME), folders);
        }
        if !rest.as_os_str().is_empty() {
            let (parent_key, parent_disk) = (key.parent()?, disk.parent()?);
            if !self.watched(parent_key, parent_disk, folders) {
                return None;
            }
            if dir && op.has(Op::CREATE | Op::RENAME) {
                self.watch_tree(&key, &disk, folders);
            }
        }
        Some(Event {
            path: caller,
            op,
            dir,
            rescan: false,
        })
    }
}

#[cfg(test)]
mod tests;

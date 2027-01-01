//! The index of the offline copy of one task folder: what is known of each path and whether its
//! bytes are kept under `files/`. The caller does the disk work each change asks for.

use std::collections::{BTreeMap, BTreeSet};

use kira_runner_proto::message::{FileEntry, FileInfo};
use serde::{Deserialize, Serialize};

/// The index's file in the cache folder, and the folder of the bytes.
pub const INDEX_NAME: &str = "index.json";
pub const DATA_DIR: &str = "files";
/// Up to this size a changed file's bytes are fetched at once; a larger one on its next read.
pub const SMALL_FILE: i64 = 1 << 20;

const MAX_SEGMENT_BYTES: usize = 255;
const MAX_PATH_BYTES: usize = 512;

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cached {
    pub size: i64,
    pub version: String,
    #[serde(skip_serializing_if = "is_false")]
    pub dir: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub refused: String,
    /// The bytes are kept, at this version.
    #[serde(skip_serializing_if = "is_false")]
    pub data: bool,
}

/// Disk work on the kept bytes, by path relative to [`DATA_DIR`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Removes the path and everything below it.
    Drop(String),
    /// Moves what is there, if anything.
    Move { from: String, to: String },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Listing {
    pub entries: Vec<FileEntry>,
    /// The cap cut the listing.
    pub cut: bool,
}

/// A clean relative slash path: no empty, `.` or `..` part, no backslash or NUL. Paths come from a
/// host, and from a file on disk, before any is joined to a folder.
pub fn valid_rel(rel: &str) -> bool {
    rel.len() <= MAX_PATH_BYTES
        && !rel.contains(['\\', '\0'])
        && rel
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && part.len() <= MAX_SEGMENT_BYTES)
}

fn depth_of(rel: &str) -> usize {
    rel.split('/').count()
}

fn below(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// A listing of `depth` parts shows every file that shallow, and folders only at its limit.
fn listable(rel: &str, dir: bool, depth: usize) -> bool {
    let parts = depth_of(rel);
    parts <= depth && (!dir || parts == depth)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    paths: BTreeMap<String, Cached>,
}

impl Index {
    /// An unreadable index is a cold cache, not an error: the next listing rebuilds it.
    pub fn load(bytes: &[u8]) -> Self {
        let read: BTreeMap<String, Cached> = serde_json::from_slice(bytes).unwrap_or_default();
        let paths = read.into_iter().filter(|(rel, _)| valid_rel(rel)).collect();
        Self { paths }
    }

    pub fn save(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&self.paths)
    }

    pub fn get(&self, rel: &str) -> Option<&Cached> {
        self.paths.get(rel)
    }

    pub fn paths(&self) -> impl Iterator<Item = (&str, &Cached)> {
        self.paths
            .iter()
            .map(|(rel, cached)| (rel.as_str(), cached))
    }

    /// Whether `rel`'s bytes are kept at `version`.
    pub fn current(&self, rel: &str, version: &str) -> bool {
        self.paths
            .get(rel)
            .is_some_and(|c| c.data && c.version == version)
    }

    /// Whether a change of `rel` to `info` is worth fetching now.
    pub fn wants_bytes(&self, rel: &str, info: &FileInfo) -> bool {
        !info.dir
            && info.refused.is_empty()
            && info.size <= SMALL_FILE
            && !self.current(rel, &info.version)
    }

    fn insert(&mut self, rel: &str, info: &FileInfo, data: bool) {
        self.paths.insert(
            rel.to_owned(),
            Cached {
                size: info.size,
                version: info.version.clone(),
                dir: info.dir,
                refused: info.refused.clone(),
                data,
            },
        );
    }

    /// `rel`'s bytes are written.
    pub fn put_file(&mut self, rel: &str, info: &FileInfo) {
        if valid_rel(rel) {
            self.insert(rel, info, true);
        }
    }

    /// Notes a path without its bytes. Bytes of another version no longer match and are dropped.
    pub fn put_info(&mut self, rel: &str, info: &FileInfo) -> Vec<Change> {
        if !valid_rel(rel) {
            return Vec::new();
        }
        let had = self.paths.get(rel).is_some_and(|c| c.data);
        let keep = had && !info.dir && self.current(rel, &info.version);
        self.insert(rel, info, keep);
        if had && !keep {
            vec![Change::Drop(rel.to_owned())]
        } else {
            Vec::new()
        }
    }

    /// Makes the index match a listing of `depth` parts: a path the listing should have shown and
    /// did not is gone. A cut listing only adds and updates.
    pub fn apply_list(
        &mut self,
        entries: &[FileEntry],
        depth: usize,
        complete: bool,
    ) -> Vec<Change> {
        let mut changes = Vec::new();
        let mut seen = BTreeSet::new();
        for entry in entries {
            seen.insert(entry.rel.as_str());
            let info = FileInfo {
                size: entry.size,
                version: entry.version.clone(),
                dir: entry.dir,
                refused: entry.refused.clone(),
            };
            changes.extend(self.put_info(&entry.rel, &info));
        }
        if complete {
            self.paths.retain(|rel, cached| {
                let keep = seen.contains(rel.as_str()) || !listable(rel, cached.dir, depth);
                if !keep && cached.data {
                    changes.push(Change::Drop(rel.clone()));
                }
                keep
            });
        }
        changes
    }

    /// Drops a path and everything below it.
    pub fn forget(&mut self, rel: &str) -> Vec<Change> {
        if !valid_rel(rel) {
            return Vec::new();
        }
        self.paths
            .retain(|path, _| path != rel && !below(path, rel));
        vec![Change::Drop(rel.to_owned())]
    }

    /// Moves a path and everything below it, over whatever was there.
    pub fn rename(&mut self, from: &str, to: &str) -> Vec<Change> {
        if from == to || !valid_rel(from) || !valid_rel(to) {
            return Vec::new();
        }
        let (moved, stayed): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut self.paths)
            .into_iter()
            .partition(|(path, _)| path == from || below(path, from));
        self.paths = stayed
            .into_iter()
            .filter(|(path, _)| path != to && !below(path, to))
            .collect();
        for (path, cached) in moved {
            self.paths
                .insert(format!("{to}{}", &path[from.len()..]), cached);
        }
        vec![
            Change::Drop(to.to_owned()),
            Change::Move {
                from: from.to_owned(),
                to: to.to_owned(),
            },
        ]
    }

    /// The offline listing: depth first, by name within a folder, folders only at the depth limit,
    /// as the live listing does. A zero `max_files` is no cap.
    pub fn list(&self, max_depth: usize, max_files: usize) -> Listing {
        let depth = max_depth.max(1);
        let mut entries: Vec<FileEntry> = self
            .paths
            .iter()
            .filter(|(rel, cached)| listable(rel, cached.dir, depth))
            .map(|(rel, cached)| FileEntry {
                rel: rel.clone(),
                size: cached.size,
                version: cached.version.clone(),
                dir: cached.dir,
                refused: cached.refused.clone(),
            })
            .collect();
        // `a/x` precedes `a.md`: part by part, not byte by byte.
        entries.sort_by(|a, b| a.rel.split('/').cmp(b.rel.split('/')));
        let cut = max_files > 0 && entries.len() > max_files;
        if cut {
            entries.truncate(max_files);
        }
        Listing { entries, cut }
    }

    /// The paths of this index that a listing of `depth` parts would have shown and did not.
    pub fn gone_by(&self, entries: &[FileEntry], depth: usize) -> Vec<String> {
        let seen: BTreeSet<&str> = entries.iter().map(|entry| entry.rel.as_str()).collect();
        self.paths
            .iter()
            .filter(|(rel, cached)| {
                !seen.contains(rel.as_str()) && listable(rel, cached.dir, depth)
            })
            .map(|(rel, _)| rel.clone())
            .collect()
    }
}

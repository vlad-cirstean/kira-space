//! File ops under a root, and watches. The runner refuses every symlink, hard link and special
//! file.

use serde::{Deserialize, Serialize};

use super::{Type, id};
use crate::wire::{is_zero, nil_list, shown};

// Error codes of file ops.
pub const CODE_NOT_EXIST: &str = "notExist";
pub const CODE_EXIST: &str = "exist";
pub const CODE_INVALID_PATH: &str = "invalidPath";
pub const CODE_UNSAFE: &str = "unsafe";
pub const CODE_TOO_LARGE: &str = "tooLarge";
pub const CODE_VERSION: &str = "versionConflict";
pub const CODE_WATCH_DISABLED: &str = "watchUnavailable";

/// A file crosses the link in pieces of this size.
pub const FILE_CHUNK: usize = 512 << 10;
/// A listing is cut at this many entries.
pub const MAX_LIST_ENTRIES: usize = 4000;
/// The most a chunked upload may reach when it asks for more than the default read cap.
pub const MAX_UPLOAD: u64 = 8 << 30;

/// One path under a file root. `version` changes when the content may have; `refused` says why a
/// symlink, hard link or special file is unusable.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileInfo {
    pub size: i64,
    pub version: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub dir: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub refused: String,
}

/// One listed path, slash-separated under the root, with its `FileInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileEntry {
    pub rel: String,
    pub size: i64,
    pub version: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub dir: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub refused: String,
}

/// Asks for a path's info. `root` is an absolute folder; `path` a clean relative slash path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileStat {
    pub t: Type<{ id::FILE_STAT }>,
    pub root: String,
    pub path: String,
}

/// Answers `FileStat` and the last chunk of `FileWrite`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileStatus {
    pub t: Type<{ id::FILE_STATUS }>,
    pub info: FileInfo,
}

/// Asks for up to [`FILE_CHUNK`] bytes from `offset`. A file over `max` answers `Error{tooLarge}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileRead {
    pub t: Type<{ id::FILE_READ }>,
    pub root: String,
    pub path: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub max: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub offset: i64,
}

/// Answers `FileRead`. A changed `info.version` between chunks means the file moved under the
/// reader.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileData {
    pub t: Type<{ id::FILE_DATA }>,
    pub info: FileInfo,
    pub offset: i64,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub data: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    pub eof: bool,
}

shown!(FileData { info, offset, eof } len { data });

/// Asks for every entry under `root` in path order. A folder at `max_depth` segments is listed,
/// not entered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileList {
    pub t: Type<{ id::FILE_LIST }>,
    pub root: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub max_depth: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub max_files: i64,
}

/// Answers `FileList`. `over` means the listing was cut at the cap.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileEntries {
    pub t: Type<{ id::FILE_ENTRIES }>,
    #[serde(with = "nil_list")]
    pub entries: Vec<FileEntry>,
    #[serde(skip_serializing_if = "is_zero")]
    pub over: bool,
}

/// Replaces a file whole. A file over [`FILE_CHUNK`] goes in order as chunks sharing `upload`; the
/// runner writes on the `last` one. `if_set` with an empty `if_version` requires absence, with a
/// version that exact one; without `if_set` the write is unconditional. A chunk that is not the
/// last answers `FileDone`, the last `FileStatus`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileWrite {
    pub t: Type<{ id::FILE_WRITE }>,
    pub root: String,
    pub path: String,
    #[serde(with = "serde_bytes", skip_serializing_if = "is_zero")]
    pub data: Vec<u8>,
    #[serde(skip_serializing_if = "is_zero")]
    pub upload: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub offset: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub last: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub if_set: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub if_version: String,
    /// The size a chunked upload may reach; 0 keeps the default read cap.
    #[serde(skip_serializing_if = "is_zero")]
    pub max: i64,
}

shown!(FileWrite { root, path, upload, offset, last, if_set, if_version, max }
    len { data });

/// Deletes a file, or a folder with everything in it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileRemove {
    pub t: Type<{ id::FILE_REMOVE }>,
    pub root: String,
    pub path: String,
}

/// Moves a file or folder; an existing target answers `Error{exist}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileRename {
    pub t: Type<{ id::FILE_RENAME }>,
    pub root: String,
    pub from: String,
    pub to: String,
}

/// Answers `FileRemove`, `FileRename` and a `FileWrite` chunk that is not the last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileDone {
    pub t: Type<{ id::FILE_DONE }>,
}

/// The first frame of a watch stream. The runner answers `FileWatching`, or
/// `Error{watchUnavailable}`, then sends `FileChange` frames until the client closes the stream.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FileWatch {
    pub t: Type<{ id::FILE_WATCH }>,
    pub root: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub max_depth: i64,
}

/// Confirms a watch and names its backend.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileWatching {
    pub t: Type<{ id::FILE_WATCHING }>,
    pub backend: String,
}

/// One coalesced batch of changed paths. `rescan` means events were lost: list everything again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileChange {
    pub t: Type<{ id::FILE_CHANGE }>,
    #[serde(skip_serializing_if = "is_zero")]
    pub paths: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub rescan: bool,
}

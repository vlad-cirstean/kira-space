//! File calls under the root the desktop sends. Every link, hard link and special file is
//! refused. Each call blocks.

use std::collections::HashMap;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kira_base::sync::lock;
use kira_files::{
    FileError, Flow, Info, Kind, Pending, Policy, RenameOptions, Service, Symlinks, Version,
    WalkOptions, WriteOptions, valid_name,
};
use kira_runner_proto::MAX_FRAME;
use kira_runner_proto::message::{
    CODE_EXIST, CODE_INTERNAL, CODE_INVALID_PATH, CODE_NOT_EXIST, CODE_TOO_LARGE, CODE_UNSAFE,
    CODE_VERSION, Error, FILE_CHUNK, FileData, FileDone, FileEntries, FileEntry, FileInfo,
    FileList, FileRead, FileRemove, FileRename, FileStat, FileStatus, FileWrite, MAX_LIST_ENTRIES,
    MAX_UPLOAD, Message,
};

/// Chunked writes one link may hold open at once.
const MAX_UPLOADS: usize = 16;
/// The encoded size a listing stays under, so its frame fits.
const LIST_BUDGET: usize = MAX_FRAME - (64 << 10);
/// The read cap of a request that names none.
const DEFAULT_MAX_READ: u64 = 64 << 20;

/// A refusal with its wire code, which the desktop turns back into its own error.
pub(crate) fn refusal(code: &str, message: String) -> Error {
    Error {
        code: code.to_owned(),
        message,
        ..Error::default()
    }
}

pub(crate) fn file_error(error: &FileError) -> Error {
    let code = match error.kind() {
        Kind::InvalidPath | Kind::Escapes => CODE_INVALID_PATH,
        Kind::Unsafe => CODE_UNSAFE,
        Kind::TooLarge => CODE_TOO_LARGE,
        Kind::Conflict => CODE_VERSION,
        Kind::Exists => CODE_EXIST,
        Kind::NotFound => CODE_NOT_EXIST,
        Kind::TooMany | Kind::Other => CODE_INTERNAL,
    };
    refusal(code, error.to_string())
}

fn invalid(detail: String) -> Error {
    refusal(
        CODE_INVALID_PATH,
        format!("fileservice: invalid path: {detail}"),
    )
}

fn io_error(error: &io::Error) -> Error {
    refusal(CODE_INTERNAL, error.to_string())
}

/// The rooted service of `root`, which is absolute and clean, and created when absent.
pub(crate) fn service(root: &str) -> Result<Service, Error> {
    let path = Path::new(root);
    if !path.is_absolute() || kira_base::path::clean(path.as_os_str().as_bytes()) != root.as_bytes()
    {
        return Err(invalid(format!("file root {root:?}")));
    }
    let policy = Policy {
        root: Some(PathBuf::from(root)),
        symlinks: Symlinks::Refuse,
        plain_only: true,
        ..Policy::default()
    };
    Service::new(policy).map_err(|error| file_error(&error))
}

/// [`service`], with the relative paths held to the strict name rule.
fn rooted(root: &str, names: &[&str]) -> Result<Service, Error> {
    for name in names {
        valid_name(Path::new(name)).map_err(|error| file_error(&error))?;
    }
    service(root)
}

fn info_of(info: &Info) -> FileInfo {
    FileInfo {
        size: i64::try_from(info.size).unwrap_or(i64::MAX),
        version: info.version.to_string(),
        dir: info.is_dir(),
        refused: info.refused.unwrap_or_default().to_owned(),
    }
}

fn status(info: &Info) -> Message {
    FileStatus {
        info: info_of(info),
        ..FileStatus::default()
    }
    .into()
}

struct Upload {
    root: String,
    path: String,
    pending: Pending,
    size: u64,
}

/// The chunked writes of one link: each a temporary file beside its target. Dropping this, when
/// the link closes, discards what never committed.
#[derive(Default)]
pub struct Uploads(Mutex<HashMap<String, Upload>>);

impl Uploads {
    /// Answers one file call; `None` for any other message.
    pub fn reply(&self, message: &Message) -> Option<Message> {
        let answered = match message {
            Message::FileStat(ask) => stat(ask),
            Message::FileRead(ask) => read(ask),
            Message::FileList(ask) => list(ask),
            Message::FileWrite(ask) => self.write(ask),
            Message::FileRemove(ask) => remove(ask),
            Message::FileRename(ask) => rename(ask),
            _ => return None,
        };
        Some(answered.unwrap_or_else(Message::Error))
    }

    /// Replaces a file whole. A single chunk writes at once; chunks sharing an upload fill one
    /// temporary file that takes the target's place on the last.
    fn write(&self, ask: &FileWrite) -> Result<Message, Error> {
        let service = rooted(&ask.root, &[&ask.path])?;
        let name = Path::new(&ask.path);
        let options = WriteOptions {
            if_version: ask.if_set.then(|| Version::from(ask.if_version.clone())),
            ..WriteOptions::default()
        };
        if ask.upload.is_empty() {
            return service
                .write(name, &ask.data, &options)
                .map(|info| status(&info))
                .map_err(|error| file_error(&error));
        }
        let Some(pending) = self.chunk(&service, ask, &options)? else {
            return Ok(FileDone::default().into());
        };
        recheck(&service, name, &options)?;
        let info = pending.commit().map_err(|error| file_error(&error))?;
        Ok(status(&info))
    }

    /// Appends one piece to its upload, which the first opens. The last one gives the upload to
    /// commit; a bad one discards it.
    fn chunk(
        &self,
        service: &Service,
        ask: &FileWrite,
        options: &WriteOptions,
    ) -> Result<Option<Pending>, Error> {
        let mut uploads = lock(&self.0);
        let offset = u64::try_from(ask.offset).ok();
        let upload = match uploads.remove(&ask.upload) {
            Some(upload) => Some(upload),
            None if offset == Some(0) && uploads.len() < MAX_UPLOADS => {
                let pending = service
                    .create(Path::new(&ask.path), options)
                    .map_err(|error| file_error(&error))?;
                Some(Upload {
                    root: ask.root.clone(),
                    path: ask.path.clone(),
                    pending,
                    size: 0,
                })
            }
            None => None,
        };
        // The default read cap, or what was asked for up to the protocol's limit.
        let limit = u64::try_from(ask.max)
            .unwrap_or_default()
            .clamp(DEFAULT_MAX_READ, MAX_UPLOAD);
        let fits = |upload: &Upload| {
            upload.root == ask.root
                && upload.path == ask.path
                && offset == Some(upload.size)
                && upload.size + ask.data.len() as u64 <= limit
        };
        let Some(mut upload) = upload.filter(fits) else {
            return Err(invalid(format!(
                "upload {:?} out of order or over the cap",
                ask.upload
            )));
        };
        upload
            .pending
            .write_all(&ask.data)
            .map_err(|error| file_error(&error))?;
        upload.size += ask.data.len() as u64;
        if ask.last {
            return Ok(Some(upload.pending));
        }
        uploads.insert(ask.upload.clone(), upload);
        Ok(None)
    }
}

/// The condition again, just before a chunked write commits: the upload ran for a while, and an
/// agent may have written the file since its first chunk.
fn recheck(service: &Service, name: &Path, options: &WriteOptions) -> Result<(), Error> {
    let Some(wanted) = &options.if_version else {
        return Ok(());
    };
    let current = match service.stat(name) {
        Ok(info) => info.version,
        Err(error) if error.kind() == Kind::NotFound => Version::absent(),
        Err(error) => return Err(file_error(&error)),
    };
    if current != *wanted {
        let why = format!(
            "fileservice: version conflict: {} is at version \"{current}\", not \"{wanted}\"",
            name.display()
        );
        return Err(refusal(CODE_VERSION, why));
    }
    Ok(())
}

fn stat(ask: &FileStat) -> Result<Message, Error> {
    rooted(&ask.root, &[&ask.path])?
        .stat(Path::new(&ask.path))
        .map(|info| status(&info))
        .map_err(|error| file_error(&error))
}

/// One chunk of a file. The desktop asks chunk by chunk and compares versions, to see a file move
/// under it.
fn read(ask: &FileRead) -> Result<Message, Error> {
    let service = rooted(&ask.root, &[&ask.path])?;
    let (file, info) = service
        .open(Path::new(&ask.path))
        .map_err(|error| file_error(&error))?;
    let limit = match u64::try_from(ask.max) {
        Ok(max @ 1..) => max,
        _ => DEFAULT_MAX_READ,
    };
    if info.size > limit {
        let why = format!(
            "fileservice: file too large: {} is {} bytes, the cap is {limit}",
            ask.path, info.size
        );
        return Err(refusal(CODE_TOO_LARGE, why));
    }
    let mut out = FileData {
        info: info_of(&info),
        offset: ask.offset,
        ..FileData::default()
    };
    let offset = match u64::try_from(ask.offset) {
        Ok(offset) if offset < info.size => offset,
        _ => {
            out.eof = true;
            return Ok(out.into());
        }
    };
    let length = (info.size - offset).min(FILE_CHUNK as u64) as usize;
    let mut data = vec![0; length];
    let mut filled = 0;
    while filled < length {
        match file.read_at(&mut data[filled..], offset + filled as u64) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(io_error(&error)),
        }
    }
    data.truncate(filled);
    out.eof = offset + filled as u64 >= info.size;
    out.data = data;
    Ok(out.into())
}

/// The root as the desktop's own store lists it: a folder the walk entered is no entry, one at
/// the depth limit is.
fn list(ask: &FileList) -> Result<Message, Error> {
    let service = service(&ask.root)?;
    let depth = usize::try_from(ask.max_depth).unwrap_or_default().max(1);
    let max_files = match usize::try_from(ask.max_files) {
        Ok(max @ 1..) => max.min(MAX_LIST_ENTRIES),
        _ => MAX_LIST_ENTRIES,
    };
    let options = WalkOptions {
        max_depth: depth,
        max_files,
        ..WalkOptions::default()
    };
    let mut out = FileEntries::default();
    let mut size = 0;
    let walked = service.walk::<FileError>(Path::new("."), &options, |entry| {
        let rel = entry.name.to_string_lossy().into_owned();
        if entry.info.is_dir() && rel.matches('/').count() + 1 < depth {
            return Ok(Flow::Continue);
        }
        size += rel.len() + 96;
        if size > LIST_BUDGET {
            out.over = true;
            return Ok(Flow::SkipAll);
        }
        let FileInfo {
            size: bytes,
            version,
            dir,
            refused,
        } = info_of(&entry.info);
        out.entries.push(FileEntry {
            rel,
            size: bytes,
            version,
            dir,
            refused,
        });
        Ok(Flow::Continue)
    });
    match walked {
        Ok(()) => {}
        Err(error) if error.kind() == Kind::TooMany => out.over = true,
        Err(error) => return Err(file_error(&error)),
    }
    Ok(out.into())
}

fn remove(ask: &FileRemove) -> Result<Message, Error> {
    let service = rooted(&ask.root, &[&ask.path])?;
    let name = Path::new(&ask.path);
    service.lstat(name).map_err(|error| file_error(&error))?;
    service
        .remove_all(name)
        .map_err(|error| file_error(&error))?;
    Ok(FileDone::default().into())
}

fn rename(ask: &FileRename) -> Result<Message, Error> {
    rooted(&ask.root, &[&ask.from, &ask.to])?
        .rename(
            Path::new(&ask.from),
            Path::new(&ask.to),
            RenameOptions { no_replace: true },
        )
        .map_err(|error| file_error(&error))?;
    Ok(FileDone::default().into())
}

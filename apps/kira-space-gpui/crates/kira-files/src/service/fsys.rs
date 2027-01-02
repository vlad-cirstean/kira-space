//! The file system a call runs on: a root handle (rooted) or the host.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{
    DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
};
use std::path::Path;
use std::time::SystemTime;

use cap_fs_ext::{DirExt as _, FollowSymlinks, OpenOptionsFollowExt as _, SystemTimeSpec};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, DirBuilder, DirBuilderExt as _, OpenOptionsExt as _};
use rustix::fs::{FileType, OFlags};
use rustix::io::Errno;

use super::FileKind;

// The host's and the root handle's types share method names and no trait.
macro_rules! meta_of {
    ($meta:ident, $modified:expr) => {
        Meta {
            mode: $meta.mode(),
            len: $meta.len(),
            modified: $modified,
            mtime_ns: i128::from($meta.mtime()) * 1_000_000_000 + i128::from($meta.mtime_nsec()),
            nlink: $meta.nlink(),
            dev: $meta.dev(),
            ino: $meta.ino(),
        }
    };
}

macro_rules! set_open {
    ($options:ident, $how:ident) => {
        $options
            .read(true)
            .write($how.write || $how.create || $how.create_new)
            .create($how.create)
            .create_new($how.create_new)
            .truncate($how.truncate)
            .append($how.append);
        if $how.mode != 0 {
            $options.mode($how.mode);
        }
    };
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Meta {
    pub(super) mode: u32,
    pub(super) len: u64,
    pub(super) modified: SystemTime,
    pub(super) mtime_ns: i128,
    pub(super) nlink: u64,
    dev: u64,
    ino: u64,
}

impl Meta {
    pub(super) fn kind(&self) -> FileKind {
        match FileType::from_raw_mode(self.mode as _) {
            FileType::RegularFile => FileKind::File,
            FileType::Directory => FileKind::Dir,
            FileType::Symlink => FileKind::Symlink,
            _ => FileKind::Other,
        }
    }

    pub(super) fn same_file(&self, other: &Self) -> bool {
        self.dev == other.dev && self.ino == other.ino
    }

    pub(super) fn of(meta: &fs::Metadata) -> io::Result<Self> {
        Ok(meta_of!(meta, meta.modified()?))
    }

    fn of_cap(meta: &cap_std::fs::Metadata) -> io::Result<Self> {
        use cap_std::fs::MetadataExt as _;
        Ok(meta_of!(meta, meta.modified()?.into_std()))
    }
}

/// How a file is opened. Without `write`, read-only.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Open {
    pub(super) write: bool,
    pub(super) create: bool,
    pub(super) create_new: bool,
    pub(super) truncate: bool,
    pub(super) append: bool,
    pub(super) mode: u32,
    /// Never follow a leaf link, nor block on a FIFO swapped in after the check.
    pub(super) guarded: bool,
}

pub(super) enum Fsys {
    Host,
    Root(Dir),
}

impl Fsys {
    pub(super) fn open_root(root: &Path) -> io::Result<Self> {
        Dir::open_ambient_dir(root, ambient_authority()).map(Self::Root)
    }

    /// A handle on a folder inside this one.
    pub(super) fn sub(&self, dir: &Path) -> io::Result<Self> {
        match self {
            Self::Host => Ok(Self::Host),
            Self::Root(root) => root.open_dir(dir).map(Self::Root),
        }
    }

    pub(super) fn open(&self, name: &Path, how: Open) -> io::Result<File> {
        match self {
            Self::Host => {
                let mut options = fs::OpenOptions::new();
                set_open!(options, how);
                if how.guarded {
                    options.custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32);
                }
                options.open(name)
            }
            Self::Root(root) => {
                let mut options = cap_std::fs::OpenOptions::new();
                set_open!(options, how);
                if how.guarded {
                    options.follow(FollowSymlinks::No);
                    options.custom_flags(OFlags::NONBLOCK.bits() as i32);
                }
                root.open_with(name, &options)
                    .map(cap_std::fs::File::into_std)
            }
        }
    }

    pub(super) fn lstat(&self, name: &Path) -> io::Result<Meta> {
        match self {
            Self::Host => Meta::of(&fs::symlink_metadata(name)?),
            Self::Root(root) => Meta::of_cap(&root.symlink_metadata(name)?),
        }
    }

    pub(super) fn stat(&self, name: &Path) -> io::Result<Meta> {
        match self {
            Self::Host => Meta::of(&fs::metadata(name)?),
            Self::Root(root) => Meta::of_cap(&root.metadata(name)?),
        }
    }

    pub(super) fn mkdir(&self, name: &Path, mode: u32) -> io::Result<()> {
        match self {
            Self::Host => fs::DirBuilder::new().mode(mode).create(name),
            Self::Root(root) => root.create_dir_with(name, DirBuilder::new().mode(mode)),
        }
    }

    pub(super) fn mkdir_all(&self, name: &Path, mode: u32) -> io::Result<()> {
        let made = match self {
            Self::Host => fs::DirBuilder::new()
                .recursive(true)
                .mode(mode)
                .create(name),
            Self::Root(root) => {
                root.create_dir_with(name, DirBuilder::new().recursive(true).mode(mode))
            }
        };
        match made {
            // A file in the way.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Errno::NOTDIR.into()),
            other => other,
        }
    }

    /// Removes a file or an empty folder.
    pub(super) fn remove(&self, name: &Path) -> io::Result<()> {
        let (file, dir) = match self {
            Self::Host => match fs::remove_file(name) {
                Ok(()) => return Ok(()),
                Err(e) => (e, fs::remove_dir(name)),
            },
            Self::Root(root) => match root.remove_file(name) {
                Ok(()) => return Ok(()),
                Err(e) => (e, root.remove_dir(name)),
            },
        };
        match dir {
            Ok(()) => Ok(()),
            Err(e) if e.raw_os_error() == Some(Errno::NOTDIR.raw_os_error()) => Err(file),
            Err(e) => Err(e),
        }
    }

    /// Removes a tree without following links; a missing name is no error.
    pub(super) fn remove_all(&self, name: &Path) -> io::Result<()> {
        let meta = match self.lstat(name) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let removed = match (self, meta.kind() == FileKind::Dir) {
            (Self::Host, true) => fs::remove_dir_all(name),
            (Self::Host, false) => fs::remove_file(name),
            (Self::Root(root), true) => root.remove_dir_all(name),
            (Self::Root(root), false) => root.remove_file(name),
        };
        match removed {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    pub(super) fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        match self {
            Self::Host => fs::rename(from, to),
            Self::Root(root) => root.rename(from, root, to),
        }
    }

    pub(super) fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
        match self {
            Self::Host => fs::hard_link(from, to),
            Self::Root(root) => root.hard_link(from, root, to),
        }
    }

    pub(super) fn set_times(&self, name: &Path, at: SystemTime) -> io::Result<()> {
        match self {
            Self::Host => {
                let since = at
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_err(io::Error::other)?;
                let time = rustix::fs::Timespec {
                    tv_sec: since.as_secs() as _,
                    tv_nsec: since.subsec_nanos() as _,
                };
                let times = rustix::fs::Timestamps {
                    last_access: time,
                    last_modification: time,
                };
                rustix::fs::utimensat(rustix::fs::CWD, name, &times, rustix::fs::AtFlags::empty())
                    .map_err(io::Error::from)
            }
            Self::Root(root) => {
                let spec = || {
                    Some(SystemTimeSpec::Absolute(
                        cap_std::time::SystemTime::from_std(at),
                    ))
                };
                root.set_times(name, spec(), spec())
            }
        }
    }

    pub(super) fn chmod(&self, name: &Path, mode: u32) -> io::Result<()> {
        let permissions = fs::Permissions::from_mode(mode);
        match self {
            Self::Host => fs::set_permissions(name, permissions),
            Self::Root(root) => {
                root.set_permissions(name, cap_std::fs::Permissions::from_std(permissions))
            }
        }
    }

    pub(super) fn read_link(&self, name: &Path) -> io::Result<std::path::PathBuf> {
        match self {
            Self::Host => fs::read_link(name),
            Self::Root(root) => root.read_link_contents(name),
        }
    }

    pub(super) fn symlink(&self, contents: &Path, name: &Path) -> io::Result<()> {
        match self {
            Self::Host => std::os::unix::fs::symlink(contents, name),
            Self::Root(root) => root.symlink_contents(contents, name),
        }
    }

    /// The names in a folder, sorted.
    pub(super) fn read_dir(&self, name: &Path) -> io::Result<Vec<OsString>> {
        let mut names = match self {
            Self::Host => fs::read_dir(name)?
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<io::Result<Vec<_>>>()?,
            Self::Root(root) => root
                .read_dir(name)?
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<io::Result<Vec<_>>>()?,
        };
        names.sort();
        Ok(names)
    }

    pub(super) fn sync_dir(&self, name: &Path) -> io::Result<()> {
        self.open(name, Open::default())?.sync_all()
    }
}

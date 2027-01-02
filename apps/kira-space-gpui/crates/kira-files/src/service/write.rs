//! Rule 5 and 6: atomic writes, new folders and temporary files.

use std::ffi::OsString;
use std::fs::{self, File};
use std::hash::{BuildHasher as _, RandomState};
use std::io::{self, Write as _};
use std::os::unix::ffi::OsStringExt as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::fsys::{Fsys, Meta, Open};
use super::path::Target;
use super::{FileKind, Info, Perm, Service, Version, WriteOptions};
use crate::error::{FileError, Kind};

const TEMP_TRIES: usize = 10_000;

/// A number for a temporary name. The name is no secret and no id: it is made exclusively, and a
/// taken one is tried again.
fn random() -> io::Result<u64> {
    Ok(RandomState::new().hash_one(()))
}

/// An atomic write under way. Nothing shows until [`Pending::commit`]; dropping it leaves nothing.
pub struct Pending {
    service: Service,
    fsys: Fsys,
    /// The temporary file, `None` once gone.
    temp: Option<PathBuf>,
    file: Option<File>,
    dest: PathBuf,
    dir: PathBuf,
    disp: PathBuf,
    /// Commit links the temporary file to the name instead of renaming over it.
    exclusive: bool,
}

impl Pending {
    fn fail(&self, op: &'static str, source: io::Error) -> FileError {
        FileError::io(op, &self.disp, source)
    }

    pub fn write_all(&mut self, data: &[u8]) -> Result<(), FileError> {
        let Some(file) = &mut self.file else {
            return Err(FileError::other("write", &self.disp, "file already closed"));
        };
        file.write_all(data).map_err(|e| self.fail("write", e))
    }

    /// Fsyncs, moves the temporary file over the target and fsyncs the folder. An error of the
    /// last step is returned though the content is in place.
    pub fn commit(mut self) -> Result<Info, FileError> {
        let (Some(file), Some(temp)) = (self.file.take(), self.temp.clone()) else {
            return Err(FileError::other(
                "commit",
                &self.disp,
                "file already closed",
            ));
        };
        // The same file after the rename, so a write racing in later is not taken for this one.
        let meta = file
            .metadata()
            .and_then(|meta| Meta::of(&meta))
            .map_err(|e| self.fail("commit", e))?;
        file.sync_all().map_err(|e| self.fail("commit", e))?;
        drop(file);
        if self.exclusive {
            self.fsys
                .hard_link(&temp, &self.dest)
                .map_err(|e| self.fail("commit", e))?;
            match self.fsys.remove(&temp) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    return Err(self.fail("commit", e));
                }
                _ => {}
            }
        } else {
            self.fsys
                .rename(&temp, &self.dest)
                .map_err(|e| self.fail("commit", e))?;
        }
        self.temp = None;
        self.fsys
            .sync_dir(&self.dir)
            .map_err(|e| self.fail("commit", e))?;
        Ok(self.service.info_of(&meta))
    }

    /// Removes the temporary file and tells why when it cannot.
    pub fn discard(mut self) -> Result<(), FileError> {
        self.file = None;
        match self.temp.take() {
            Some(temp) => self.fsys.remove(&temp).map_err(|e| self.fail("discard", e)),
            None => Ok(()),
        }
    }
}

impl io::Write for Pending {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match &mut self.file {
            Some(file) => file.write(data),
            None => Err(io::Error::other("file already closed")),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.file {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.file = None;
        if let Some(temp) = self.temp.take()
            && let Err(e) = self.fsys.remove(&temp)
        {
            tracing::warn!(scope = "files", error = %e, "temporary file left behind");
        }
    }
}

/// A new 0600 file, removed on drop.
#[derive(Debug)]
pub struct TempFile(PathBuf);

impl TempFile {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_file(&self.0)
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(scope = "files", error = %e, "temporary file left behind");
        }
    }
}

/// A new 0700 folder, removed with everything in it on drop.
#[derive(Debug)]
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0)
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(scope = "files", error = %e, "temporary folder left behind");
        }
    }
}

impl Service {
    /// The write target's current file; a host-wide leaf link is followed so the link survives.
    fn existing_target(&self, target: &mut Target) -> Result<Option<Meta>, FileError> {
        let mut existing = target.leaf;
        if self.follows() {
            existing = match target.fsys.lstat(&target.name) {
                Ok(meta) => Some(meta),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(target.fail("create", e)),
            };
            if existing.is_some_and(|meta| meta.kind() == FileKind::Symlink)
                && self.root.is_none()
                && let Ok(real) = fs::canonicalize(&target.name)
            {
                existing = Some(
                    target
                        .fsys
                        .lstat(&real)
                        .map_err(|e| target.fail("create", e))?,
                );
                target.name.clone_from(&real);
                target.abs = real;
            }
        }
        let Some(meta) = existing else {
            return Ok(None);
        };
        let shown = target.disp.display();
        if meta.kind() == FileKind::Dir {
            let detail = format!("{shown} is a folder");
            return Err(target.refuse("create", Kind::InvalidPath, detail));
        }
        if let Some(why) = self.refusal(&meta) {
            let detail = format!("{shown} is a {why}");
            return Err(target.refuse("create", Kind::Unsafe, detail));
        }
        Ok(Some(meta))
    }

    /// Starts a streamed atomic write (rules 5 and 6): parents are created and `if_version`
    /// checked now, the file lands on commit.
    pub fn create(&self, name: &Path, options: &WriteOptions) -> Result<Pending, FileError> {
        let mut target = self.target(name, false, true)?;
        let existing = self.existing_target(&mut target)?;
        let shown = name.display();
        if options.exclusive {
            if existing.is_some() {
                let detail = shown.to_string();
                return Err(target.refuse("create", Kind::Exists, detail));
            }
        } else if let Some(wanted) = &options.if_version {
            let changed = match existing {
                None if *wanted != Version::absent() => Some("is gone"),
                Some(meta) if *wanted != Version::of(&meta) => Some("changed"),
                _ => None,
            };
            if let Some(how) = changed {
                let detail = format!("{shown} {how}");
                return Err(target.refuse("create", Kind::Conflict, detail));
            }
        }
        self.open_pending(target, options)
    }

    fn open_pending(&self, target: Target, options: &WriteOptions) -> Result<Pending, FileError> {
        let Target {
            fsys, name, disp, ..
        } = target;
        let failed = |e: io::Error| FileError::io("create", &disp, e);
        let parent = match name.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let Some(leaf) = name.file_name() else {
            return Err(failed(rustix::io::Errno::INVAL.into()));
        };
        if self.root.is_none() || parent != Path::new(".") {
            fsys.mkdir_all(&parent, self.dir_perm()).map_err(failed)?;
        }
        // Rooted, the rest runs inside a handle of the folder, so all of it stays in one folder.
        let (fsys, dir, dest) = match &self.root {
            None => (fsys, parent, name.clone()),
            Some(_) => (
                fsys.sub(&parent).map_err(failed)?,
                PathBuf::from("."),
                PathBuf::from(leaf),
            ),
        };
        let mode = options.mode.unwrap_or_else(|| self.file_perm()) & 0o777;
        // `create` is the mode at the open, less the umask; `exact` is set afterwards.
        let (mut create, mut exact) = match options.perm {
            Perm::Static => (0o600, Some(mode)),
            Perm::Default | Perm::Keep => (mode, None),
        };
        if options.perm == Perm::Keep {
            match fsys.lstat(&dest) {
                Ok(meta) if meta.kind() == FileKind::File => {
                    create = meta.mode & 0o777;
                    exact = Some(create);
                }
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(failed(e)),
                _ => {}
            }
        }
        let how = Open {
            write: true,
            create_new: true,
            mode: create,
            ..Open::default()
        };
        let mut tries = 0;
        let (temp, file) = loop {
            let mut temp_name = OsString::from(".");
            temp_name.push(leaf);
            temp_name.push((random().map_err(failed)? >> 1).to_string());
            let temp = match &self.root {
                None => dir.join(temp_name),
                Some(_) => PathBuf::from(temp_name),
            };
            match fsys.open(&temp, how) {
                Ok(file) => break (temp, file),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < TEMP_TRIES => {
                    tries += 1;
                }
                Err(e) => return Err(failed(e)),
            }
        };
        // Owned from here, so an early return removes the temporary file.
        let pending = Pending {
            service: self.clone(),
            fsys,
            temp: Some(temp),
            file: Some(file),
            dest,
            dir,
            disp: disp.clone(),
            exclusive: options.exclusive,
        };
        if let (Some(exact), Some(file)) = (exact, &pending.file) {
            let current = file.metadata().map_err(failed)?.permissions().mode() & 0o777;
            if current != exact {
                file.set_permissions(fs::Permissions::from_mode(exact))
                    .map_err(failed)?;
            }
        }
        Ok(pending)
    }

    pub fn write(
        &self,
        name: &Path,
        data: &[u8],
        options: &WriteOptions,
    ) -> Result<Info, FileError> {
        let mut pending = self.create(name, options)?;
        pending.write_all(data)?;
        pending.commit()
    }

    /// The file at `name` open for appending, made with its parents when absent, and emptied
    /// first when it holds more than `cap` bytes. For a log that another program writes too.
    pub fn append(&self, name: &Path, cap: u64) -> Result<File, FileError> {
        let target = self.target(name, false, true)?;
        if let Some(parent) = target.name.parent() {
            target
                .fsys
                .mkdir_all(parent, self.dir_perm())
                .map_err(|e| target.fail("mkdir", e))?;
        }
        let how = Open {
            write: true,
            create: true,
            append: true,
            mode: self.file_perm(),
            guarded: true,
            ..Open::default()
        };
        let file = target
            .fsys
            .open(&target.name, how)
            .map_err(|e| target.fail("append", e))?;
        if file.metadata().map_err(|e| target.fail("append", e))?.len() > cap {
            file.set_len(0).map_err(|e| target.fail("truncate", e))?;
        }
        Ok(file)
    }

    /// The folder temporary files go in; `None` is the system's (host-wide) or the root.
    fn temp_base(&self, dir: Option<&Path>) -> Result<PathBuf, FileError> {
        match dir {
            Some(dir) => self.path(dir),
            None => Ok(self.root.clone().unwrap_or_else(std::env::temp_dir)),
        }
    }

    /// A new 0600 file holding `data`. A `*` in `pattern` is where the random part goes.
    pub fn temp_file(
        &self,
        dir: Option<&Path>,
        pattern: &str,
        data: &[u8],
    ) -> Result<TempFile, FileError> {
        let shown = dir.unwrap_or(Path::new(""));
        let base = self.temp_base(dir)?;
        let failed = |e: io::Error| FileError::io("tempfile", shown, e);
        let (path, mut file) = make_temp(&base, pattern, |path| {
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
        })
        .map_err(failed)?;
        let temp = TempFile(path);
        file.write_all(data).map_err(failed)?;
        Ok(temp)
    }

    pub fn temp_dir(&self, dir: Option<&Path>, pattern: &str) -> Result<TempDir, FileError> {
        let shown = dir.unwrap_or(Path::new(""));
        let base = self.temp_base(dir)?;
        let (path, ()) = make_temp(&base, pattern, |path| {
            fs::DirBuilder::new().mode(0o700).create(path)
        })
        .map_err(|e| FileError::io("tempdir", shown, e))?;
        Ok(TempDir(path))
    }

    pub fn mkdir(&self, name: &Path) -> Result<(), FileError> {
        let target = self.target(name, false, true)?;
        target
            .fsys
            .mkdir(&target.name, self.dir_perm())
            .map_err(|e| target.fail("mkdir", e))
    }

    /// A symlink at `link` to `contents`, which is stored as given and not resolved.
    pub fn symlink(&self, contents: &Path, link: &Path) -> Result<(), FileError> {
        let target = self.target(link, false, false)?;
        target
            .fsys
            .symlink(contents, &target.name)
            .map_err(|e| target.fail("symlink", e))
    }

    pub fn mkdir_all(&self, name: &Path) -> Result<(), FileError> {
        let target = self.target(name, true, true)?;
        target
            .fsys
            .mkdir_all(&target.name, self.dir_perm())
            .map_err(|e| target.fail("mkdir", e))
    }

    /// Sets access and modification time.
    pub fn set_times(&self, name: &Path, at: SystemTime) -> Result<(), FileError> {
        let target = self.target(name, false, true)?;
        target
            .fsys
            .set_times(&target.name, at)
            .map_err(|e| target.fail("chtimes", e))
    }
}

fn make_temp<T>(
    base: &Path,
    pattern: &str,
    mut make: impl FnMut(&Path) -> io::Result<T>,
) -> io::Result<(PathBuf, T)> {
    let bytes = pattern.as_bytes();
    if bytes.contains(&b'/') {
        return Err(io::Error::other("pattern contains path separator"));
    }
    let (prefix, suffix) = match pattern.rsplit_once('*') {
        Some(parts) => parts,
        None => (pattern, ""),
    };
    let mut tries = 0;
    loop {
        let mut name = prefix.as_bytes().to_vec();
        name.extend_from_slice((random()? as u32).to_string().as_bytes());
        name.extend_from_slice(suffix.as_bytes());
        let path = base.join(OsString::from_vec(name));
        match make(&path) {
            Ok(made) => return Ok((path, made)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < TEMP_TRIES => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

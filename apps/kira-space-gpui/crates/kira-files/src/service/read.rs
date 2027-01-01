//! Reading, under the same checks for a whole read and an open file.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

use super::fsys::{Meta, Open};
use super::path::Target;
use super::{FileKind, Info, Service};
use crate::error::{FileError, Kind};

const SWAP_RETRIES: usize = 8;

enum Opened {
    File(File, Meta),
    /// The leaf was replaced between the check and the open, as by an atomic rename. Only a swap
    /// that persists is refused.
    Swapped,
}

impl Service {
    /// The entry's info without reading it; a refused entry (rule 4) is unsafe.
    pub fn stat(&self, name: &Path) -> Result<Info, FileError> {
        let target = self.target(name, true, true)?;
        let meta = if self.follows() {
            target
                .fsys
                .stat(&target.name)
                .map_err(|e| target.fail("stat", e))?
        } else {
            target.leaf.ok_or_else(|| target.missing("stat"))?
        };
        if let Some(why) = self.refusal(&meta) {
            let detail = format!("{} is a {why}", name.display());
            return Err(target.refuse("stat", Kind::Unsafe, detail));
        }
        Ok(self.info_of(&meta))
    }

    /// The entry's own info, a leaf link included; refusals show in [`Info::refused`].
    pub fn lstat(&self, name: &Path) -> Result<Info, FileError> {
        let target = self.target(name, true, false)?;
        let meta = match target.leaf {
            Some(meta) => meta,
            None => target
                .fsys
                .lstat(&target.name)
                .map_err(|e| target.fail("lstat", e))?,
        };
        Ok(self.info_of(&meta))
    }

    /// Whether `name` exists; a dangling link counts.
    pub fn exists(&self, name: &Path) -> Result<bool, FileError> {
        match self.lstat(name) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == Kind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn opener(&self, target: &Target, op: &'static str) -> Result<Opened, FileError> {
        let shown = target.disp.display();
        let lstated = target.leaf;
        if !self.follows() {
            let leaf = lstated.ok_or_else(|| target.missing(op))?;
            if leaf.kind() == FileKind::Dir {
                let detail = format!("{shown} is a folder");
                return Err(target.refuse(op, Kind::InvalidPath, detail));
            }
            if let Some(why) = self.refusal(&leaf) {
                let detail = format!("{shown} is a {why}");
                return Err(target.refuse(op, Kind::Unsafe, detail));
            }
        }
        let how = Open {
            guarded: self.policy.plain_only || !self.follows(),
            ..Open::default()
        };
        let file = match target.fsys.open(&target.name, how) {
            Ok(file) => file,
            Err(e)
                if !self.follows()
                    && e.kind() != io::ErrorKind::NotFound
                    && e.kind() != io::ErrorKind::PermissionDenied =>
            {
                let detail = format!("{shown}: {}", target.fail(op, e).reason());
                return Err(target.refuse(op, Kind::Unsafe, detail));
            }
            Err(e) => return Err(target.fail(op, e)),
        };
        let meta = file
            .metadata()
            .and_then(|meta| Meta::of(&meta))
            .map_err(|e| target.fail(op, e))?;
        if meta.kind() == FileKind::Dir {
            let detail = format!("{shown} is a folder");
            return Err(target.refuse(op, Kind::InvalidPath, detail));
        }
        if let Some(why) = self.refusal(&meta) {
            let detail = format!("{shown} is a {why}");
            return Err(target.refuse(op, Kind::Unsafe, detail));
        }
        if lstated.is_some_and(|leaf| !leaf.same_file(&meta)) {
            return Ok(Opened::Swapped);
        }
        Ok(Opened::File(file, meta))
    }

    fn open_file(&self, name: &Path, op: &'static str) -> Result<(Target, File, Meta), FileError> {
        for _ in 0..SWAP_RETRIES {
            let target = self.target(name, false, true)?;
            if let Opened::File(file, meta) = self.opener(&target, op)? {
                return Ok((target, file, meta));
            }
        }
        let detail = format!("{} changed while opening", name.display());
        Err(FileError::policy(Kind::Unsafe, detail).at(op, name))
    }

    /// The file and its info; over `max` bytes (rule 7) is too large.
    pub fn read(&self, name: &Path, max: u64) -> Result<(Vec<u8>, Info), FileError> {
        let max = self.max_read(max);
        let (target, mut file, meta) = self.open_file(name, "read")?;
        let shown = name.display();
        if meta.len > max {
            let detail = format!("{shown} is {} bytes, the cap is {max}", meta.len);
            return Err(target.refuse("read", Kind::TooLarge, detail));
        }
        let mut data = Vec::with_capacity(meta.len as usize);
        (&mut file)
            .take(max.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|e| target.fail("read", e))?;
        if data.len() as u64 > max {
            let detail = format!("{shown} grew past {max} bytes");
            return Err(target.refuse("read", Kind::TooLarge, detail));
        }
        Ok((data, self.info_of(&meta)))
    }

    /// The file for streaming, read-only, under the checks of [`Service::read`].
    pub fn open(&self, name: &Path) -> Result<(File, Info), FileError> {
        let (_, file, meta) = self.open_file(name, "open")?;
        Ok((file, self.info_of(&meta)))
    }
}

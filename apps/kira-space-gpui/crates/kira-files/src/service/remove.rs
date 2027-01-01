//! Removing and renaming; a leaf link is acted on itself, never followed.

use std::io;
use std::path::Path;

use super::copy::parent_of;
use super::path::{Target, quote};
use super::{RenameOptions, Service};
use crate::error::{FileError, Kind};

impl Service {
    fn removal(&self, name: &Path) -> Result<Option<Target>, FileError> {
        match self.target(name, false, false) {
            Ok(target) => Ok(Some(target)),
            Err(e) if e.kind() == Kind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Removes a file or an empty folder; a missing name is no error.
    pub fn remove(&self, name: &Path) -> Result<(), FileError> {
        let Some(target) = self.removal(name)? else {
            return Ok(());
        };
        match target.fsys.remove(&target.name) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(target.fail("remove", e)),
            _ => Ok(()),
        }
    }

    /// Removes `name` and everything below it, never the root; a missing name is no error.
    pub fn remove_all(&self, name: &Path) -> Result<(), FileError> {
        let Some(target) = self.removal(name)? else {
            return Ok(());
        };
        if self.root.is_none() && target.name.parent().is_none() {
            let detail = format!("{} is a file system root", quote(name.as_os_str()));
            return Err(target.refuse("removeall", Kind::InvalidPath, detail));
        }
        target
            .fsys
            .remove_all(&target.name)
            .map_err(|e| target.fail("removeall", e))
    }

    pub fn rename(&self, from: &Path, to: &Path, options: RenameOptions) -> Result<(), FileError> {
        let source = self.target(from, false, false)?;
        let dest = self.target(to, false, false)?;
        if self.follows() {
            source
                .fsys
                .lstat(&source.name)
                .map_err(|e| source.fail("rename", e))?;
        } else if source.leaf.is_none() {
            return Err(source.missing("rename"));
        }
        if options.no_replace {
            let exists = if self.follows() {
                dest.fsys.lstat(&dest.name).is_ok()
            } else {
                dest.leaf.is_some()
            };
            if exists {
                let detail = to.display().to_string();
                return Err(dest.refuse("rename", Kind::Exists, detail));
            }
        }
        let dir = parent_of(&dest.name);
        if self.root.is_none() || dir != Path::new(".") {
            dest.fsys
                .mkdir_all(&dir, self.dir_perm())
                .map_err(|e| dest.fail("rename", e))?;
        }
        source
            .fsys
            .rename(&source.name, &dest.name)
            .map_err(|e| source.fail("rename", e))?;
        let left = parent_of(&source.name);
        let synced = (left != dir).then_some(left);
        for folder in synced.iter().chain([&dir]) {
            dest.fsys
                .sync_dir(folder)
                .map_err(|e| dest.fail("rename", e))?;
        }
        Ok(())
    }
}

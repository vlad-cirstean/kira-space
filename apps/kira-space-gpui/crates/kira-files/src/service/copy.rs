//! Rule 10: copy a tree, prove the copy, then put it in place.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::fsys::{Fsys, Open};
use super::path::Target;
use super::{FileKind, Service};
use crate::error::FileError;

enum Failure {
    Io(io::Error),
    Verify(String),
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

fn digest(mut file: File) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 32 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hash.finalize().into()),
            Ok(n) => hash.update(&buffer[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

impl Service {
    /// The sha256 of a file, in hex.
    pub fn hash(&self, name: &Path) -> Result<String, FileError> {
        let (file, _) = self.open(name)?;
        let sum = digest(file).map_err(|e| FileError::io("hash", name, e))?;
        Ok(sum.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// Copies the tree at `from` to `to` of `dst` through `<to>.tmp` (rule 10).
    pub fn copy(&self, from: &Path, dst: &Service, to: &Path) -> Result<(), FileError> {
        let source = self.target(from, true, false)?;
        let last = dst.target(to, false, false)?;
        let mut temp_name = to.as_os_str().to_owned();
        temp_name.push(".tmp");
        let temp = dst.target(Path::new(&temp_name), false, false)?;
        temp.fsys
            .remove_all(&temp.name)
            .map_err(|e| temp.fail("copy", e))?;
        ensure_dir(&last, dst.dir_perm()).map_err(|e| last.fail("copy", e))?;
        let failed = |e: Failure| match e {
            Failure::Io(e) => source.fail("copy", e),
            Failure::Verify(text) => FileError::other("copy", &source.disp, text),
        };
        copy_tree(&source.fsys, &source.name, &temp.fsys, &temp.name).map_err(failed)?;
        verify_tree(&source.fsys, &source.name, &temp.fsys, &temp.name).map_err(failed)?;
        temp.fsys
            .rename(&temp.name, &last.name)
            .map_err(|e| last.fail("copy", e))?;
        last.fsys
            .sync_dir(&parent_of(&last.name))
            .map_err(|e| last.fail("copy", e))
    }
}

pub(super) fn parent_of(name: &Path) -> PathBuf {
    match name.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        Some(_) => PathBuf::from("."),
        None => name.to_path_buf(),
    }
}

fn ensure_dir(target: &Target, mode: u32) -> io::Result<()> {
    let dir = parent_of(&target.name);
    if dir == Path::new(".") {
        return Ok(());
    }
    target.fsys.mkdir_all(&dir, mode)
}

fn copy_tree(from: &Fsys, source: &Path, to: &Fsys, dest: &Path) -> Result<(), Failure> {
    let meta = from.lstat(source)?;
    match meta.kind() {
        FileKind::Dir => {
            to.mkdir_all(dest, 0o700)?;
            for name in from.read_dir(source)? {
                copy_tree(from, &source.join(&name), to, &dest.join(&name))?;
            }
            to.chmod(dest, meta.mode & 0o777)?;
        }
        FileKind::Symlink => {
            let link = from.read_link(source)?;
            to.remove_all(dest)?;
            to.symlink(&link, dest)?;
        }
        FileKind::File => copy_file(from, source, to, dest, meta.mode & 0o777)?,
        FileKind::Other => {}
    }
    Ok(())
}

fn copy_file(from: &Fsys, source: &Path, to: &Fsys, dest: &Path, mode: u32) -> io::Result<()> {
    let mut input = from.open(source, Open::default())?;
    let how = Open {
        write: true,
        create: true,
        truncate: true,
        mode: 0o600,
        ..Open::default()
    };
    let mut output = to.open(dest, how)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    drop(output);
    to.chmod(dest, mode)
}

/// Fails unless every entry of the source is in the copy with the same type, size and content. A
/// copy with more is fine.
fn verify_tree(from: &Fsys, source: &Path, to: &Fsys, dest: &Path) -> Result<(), Failure> {
    same_entry(from, source, to, dest)?;
    if from.lstat(source)?.kind() != FileKind::Dir {
        return Ok(());
    }
    for name in from.read_dir(source)? {
        verify_tree(from, &source.join(&name), to, &dest.join(&name))?;
    }
    Ok(())
}

fn same_entry(from: &Fsys, source: &Path, to: &Fsys, dest: &Path) -> Result<(), Failure> {
    let a = from.lstat(source)?;
    let b = to.lstat(dest)?;
    let differs = |what: &str| {
        Err(Failure::Verify(format!(
            "verify {}: {what} differs",
            source.display()
        )))
    };
    if a.kind() != b.kind() {
        return differs("type");
    }
    match a.kind() {
        FileKind::Symlink if from.read_link(source)? != to.read_link(dest)? => {
            differs("link target")
        }
        FileKind::File if a.len != b.len => differs("size"),
        FileKind::File => {
            let original = digest(from.open(source, Open::default())?)?;
            let copied = digest(to.open(dest, Open::default())?)?;
            if original != copied {
                return differs("content");
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

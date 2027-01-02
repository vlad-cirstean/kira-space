//! The one exclusive, non-blocking advisory file lock.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

use rustix::fs::{FlockOperation, flock};

/// The lock is held while this lives.
#[derive(Debug)]
pub struct FileLock {
    file: File,
}

/// Unlocks rather than only closing: a child being spawned shares the open file until it execs,
/// and would keep the lock that long.
impl Drop for FileLock {
    fn drop(&mut self) {
        // The close that follows releases it in any case.
        flock(&self.file, FlockOperation::Unlock).ok();
    }
}

/// `None` means another holder has it, which is no failure.
pub fn try_lock(path: &Path) -> io::Result<Option<FileLock>> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    match flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(FileLock { file })),
        Err(e) if e == rustix::io::Errno::WOULDBLOCK => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Whether another holder has the lock at `path`. Creates and writes nothing.
pub fn held(path: &Path) -> io::Result<bool> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    match flock(&file, FlockOperation::NonBlockingLockShared) {
        // Dropping it releases the lock taken to find out.
        Ok(()) => {
            drop(FileLock { file });
            Ok(false)
        }
        Err(e) if e == rustix::io::Errno::WOULDBLOCK => Ok(true),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second descriptor of the open file is what a child holds between its fork and its exec.
    #[test]
    fn a_dropped_lock_is_free_while_its_file_is_still_open() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("lock");
        let first = try_lock(&path)?.expect("free");
        let _inherited = first.file.try_clone()?;
        assert!(try_lock(&path)?.is_none());
        drop(first);
        assert!(try_lock(&path)?.is_some());
        Ok(())
    }
}

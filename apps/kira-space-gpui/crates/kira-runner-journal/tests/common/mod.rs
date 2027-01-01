//! What the journal's test programs share.

use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kira_runner_journal::{File, Fs, Open, OsFs, Record, Session, SessionOptions};

/// Options of a session that syncs only when told to.
pub(crate) fn no_syncer(segment_size: u64) -> SessionOptions {
    SessionOptions {
        segment_size,
        sync_interval: None,
        ..SessionOptions::default()
    }
}

pub(crate) fn read_from(session: &Session, from: u64) -> Vec<Record> {
    let mut reader = session.read(from).unwrap();
    std::iter::from_fn(|| reader.next_record().unwrap()).collect()
}

/// A disk that lands half of a write before failing, as a full one does.
#[derive(Default)]
pub(crate) struct DiskFs {
    pub(crate) full: Arc<AtomicBool>,
}

struct DiskFile {
    file: Box<dyn File>,
    full: Arc<AtomicBool>,
}

impl Read for DiskFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Write for DiskFile {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.full.load(Ordering::SeqCst) {
            self.file.write_all(&buffer[..buffer.len() / 2])?;
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.file.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl File for DiskFile {
    fn sync(&mut self) -> io::Result<()> {
        self.file.sync()
    }

    fn truncate(&mut self, size: u64) -> io::Result<()> {
        self.file.truncate(size)
    }
}

impl Fs for DiskFs {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        OsFs.create_dir_all(path)
    }

    fn open(&self, path: &Path, how: Open) -> io::Result<Box<dyn File>> {
        Ok(Box::new(DiskFile {
            file: OsFs.open(path, how)?,
            full: Arc::clone(&self.full),
        }))
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        OsFs.remove(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        OsFs.rename(from, to)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<std::ffi::OsString>> {
        OsFs.read_dir(path)
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        OsFs.file_len(path)
    }

    fn sync_dir(&self, path: &Path) -> io::Result<()> {
        OsFs.sync_dir(path)
    }
}

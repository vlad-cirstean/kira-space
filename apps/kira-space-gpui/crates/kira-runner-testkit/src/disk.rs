//! The journal's filesystem with the failures a disk gives: torn writes, failed syncs, and no space
//! after a byte budget until healed.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use fastrand::Rng;
use kira_base::sync::lock;
use kira_runner_journal::{File, Fs, Open, OsFs};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskCounts {
    /// Writes that failed after writing a prefix.
    pub torn: u64,
    /// Writes that met a full disk.
    pub full: u64,
    pub sync_failed: u64,
}

struct State {
    rng: Rng,
    /// Bytes left before the disk is full; unlimited when none.
    budget: Option<u64>,
    tear: f64,
    sync: f64,
    counts: DiskCounts,
}

impl State {
    /// How much of a write of `len` bytes lands, and the error after it.
    fn write(&mut self, len: usize) -> (usize, Option<io::Error>) {
        match self.budget {
            Some(left) if len as u64 > left => {
                self.budget = Some(0);
                self.counts.full += 1;
                (left as usize, Some(io::ErrorKind::StorageFull.into()))
            }
            _ if self.tear > 0.0 && self.rng.f64() < self.tear => {
                self.counts.torn += 1;
                let cut = self.rng.usize(0..=len);
                (cut, Some(io::Error::other("injected torn write")))
            }
            _ => {
                if let Some(left) = &mut self.budget {
                    *left -= len as u64;
                }
                (len, None)
            }
        }
    }
}

/// [`OsFs`] under a fault plan. A clone shares it, so a test keeps one and hands one to the
/// journal.
#[derive(Clone)]
pub struct ChaosFs {
    state: Arc<Mutex<State>>,
}

impl ChaosFs {
    pub fn new(seed: u64) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                rng: Rng::with_seed(seed),
                budget: None,
                tear: 0.0,
                sync: 0.0,
                counts: DiskCounts::default(),
            })),
        }
    }

    /// Each write fails with probability `tear`, after a random prefix, and each sync with `sync`.
    pub fn chaos(&self, tear: f64, sync: f64) {
        let mut state = lock(&self.state);
        state.tear = tear;
        state.sync = sync;
    }

    /// Lets `bytes` more through, then every write meets a full disk until [`ChaosFs::heal`].
    pub fn fill_after(&self, bytes: u64) {
        lock(&self.state).budget = Some(bytes);
    }

    pub fn heal(&self) {
        lock(&self.state).budget = None;
    }

    pub fn counts(&self) -> DiskCounts {
        lock(&self.state).counts
    }
}

struct ChaosFile {
    file: Box<dyn File>,
    state: Arc<Mutex<State>>,
}

impl Read for ChaosFile {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.file.read(into)
    }
}

impl Write for ChaosFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let (landed, error) = lock(&self.state).write(bytes.len());
        match error {
            None => self.file.write(bytes),
            Some(error) => {
                self.file.write_all(&bytes[..landed])?;
                Err(error)
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl File for ChaosFile {
    fn sync(&mut self) -> io::Result<()> {
        {
            let mut state = lock(&self.state);
            if state.sync > 0.0 && state.rng.f64() < state.sync {
                state.counts.sync_failed += 1;
                return Err(io::Error::other("injected sync failure"));
            }
        }
        self.file.sync()
    }

    fn truncate(&mut self, size: u64) -> io::Result<()> {
        self.file.truncate(size)
    }
}

impl Fs for ChaosFs {
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        OsFs.create_dir_all(path)
    }

    fn open(&self, path: &Path, how: Open) -> io::Result<Box<dyn File>> {
        Ok(Box::new(ChaosFile {
            file: OsFs.open(path, how)?,
            state: Arc::clone(&self.state),
        }))
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        OsFs.remove(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        OsFs.rename(from, to)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<OsString>> {
        OsFs.read_dir(path)
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        OsFs.file_len(path)
    }

    fn sync_dir(&self, path: &Path) -> io::Result<()> {
        OsFs.sync_dir(path)
    }
}

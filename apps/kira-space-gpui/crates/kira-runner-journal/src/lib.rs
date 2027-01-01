//! The runner's session journal: append-only CRC32C segments, torn-tail recovery, output
//! retention and full-disk handling. The format on disk is the Go runner's. Every call blocks.

#![forbid(unsafe_code)]

mod cancel;
mod error;
mod fs;
mod log;
mod reader;
mod record;
mod session;

use std::sync::{Mutex, MutexGuard, PoisonError};

pub use cancel::Cancel;
pub use error::Error;
pub use fs::{File, Fs, Open, OsFs};
pub use log::RecoverReport;
pub use reader::Reader;
pub use record::{Gap, GapReason, Kind, MAX_PAYLOAD, Record, decode_gap, encode_gap};
pub use session::{Recovery, Session, SessionOptions};

/// A panic under a lock leaves the journal's state as whole as a process kill would.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

//! The journal of one agent session: an output log capped by retention and an events log with
//! no cap. Both share one run of numbers from 1, without holes.

use kira_base::sync::lock;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use backon::{BlockingRetryable, ExponentialBuilder};

use crate::log::{DEFAULT_SEGMENT_SIZE, Log, LogOptions};
use crate::{
    Cancel, Error, Fs, Gap, GapReason, Kind, OsFs, Reader, Record, RecoverReport, encode_gap,
};

const DEFAULT_OUTPUT_RETAIN: u64 = 8 << 20;
const DEFAULT_SYNC_INTERVAL: Duration = Duration::from_millis(200);
const DEFAULT_RETRY_INITIAL: Duration = Duration::from_millis(100);
const DEFAULT_RETRY_MAX: Duration = Duration::from_secs(5);
const LOG_DIRS: [&str; 2] = ["output", "events"];

#[derive(Clone)]
pub struct SessionOptions {
    pub fs: Arc<dyn Fs>,
    pub segment_size: u64,
    /// Bounds the output kept: the newest segments holding at least this many bytes. 0 keeps
    /// everything.
    pub output_retain: u64,
    /// How often output and line records are synced. None leaves it to [`Session::sync`].
    pub sync_interval: Option<Duration>,
    /// The first and the longest wait of [`Session::append_wait`] while the disk is full.
    pub retry_initial: Duration,
    pub retry_max: Duration,
    /// Called with true when [`Session::append_wait`] first meets a full disk, and with false
    /// once there is space or the wait is cancelled.
    pub on_pause: Option<Arc<dyn Fn(bool) + Send + Sync>>,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            fs: Arc::new(OsFs),
            segment_size: DEFAULT_SEGMENT_SIZE,
            output_retain: DEFAULT_OUTPUT_RETAIN,
            sync_interval: Some(DEFAULT_SYNC_INTERVAL),
            retry_initial: DEFAULT_RETRY_INITIAL,
            retry_max: DEFAULT_RETRY_MAX,
            on_pause: None,
        }
    }
}

/// What [`Session::open`] repaired.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    pub output: RecoverReport,
    pub events: RecoverReport,
}

struct State {
    next: u64,
    /// Bytes dropped while the disk was full, announced by the next gap.
    lost: u64,
}

struct Shared {
    output: Log,
    events: Log,
    /// Held across an append, so numbers reach the logs in order.
    state: Mutex<State>,
    /// A failed sync of the background thread, reported by close.
    sync_error: Mutex<Option<Error>>,
}

impl Shared {
    fn log_for(&self, kind: Kind) -> &Log {
        match kind {
            Kind::Output => &self.output,
            _ => &self.events,
        }
    }

    /// Takes the next number and writes. A failed write uses no number. A pending disk loss is
    /// announced first, so the gap precedes the record that follows the loss.
    fn append_locked(&self, state: &mut State, kind: Kind, payload: &[u8]) -> Result<u64, Error> {
        if state.lost > 0 {
            let gap = Gap {
                reason: GapReason::Disk,
                from: 0,
                to: 0,
                bytes: state.lost,
            };
            self.events
                .append(Kind::Gap, state.next, &encode_gap(gap))?;
            state.next += 1;
            state.lost = 0;
        }
        let seq = state.next;
        self.log_for(kind).append(kind, seq, payload)?;
        state.next += 1;
        Ok(seq)
    }

    fn write(&self, kind: Kind, payload: &[u8]) -> Result<u64, Error> {
        self.append_locked(&mut lock(&self.state), kind, payload)
    }

    fn sync(&self) -> Result<(), Error> {
        let output = self.output.sync();
        let events = self.events.sync();
        output.and(events)
    }

    fn close_logs(&self) -> Result<(), Error> {
        let output = self.output.close();
        let events = self.events.close();
        output.and(events)
    }
}

/// Every call blocks.
pub struct Session {
    dir: PathBuf,
    options: SessionOptions,
    shared: Arc<Shared>,
    recovery: Recovery,
    stop: Cancel,
    syncer: Mutex<Option<JoinHandle<()>>>,
    closed: Mutex<bool>,
}

impl Session {
    /// Opens or makes the journal in `dir` and recovers it. Each log that lost records to
    /// mid-file corruption gets one corrupt gap.
    pub fn open(dir: &Path, options: SessionOptions) -> Result<Self, Error> {
        let log = |name: &str, retain| {
            let log_options = LogOptions {
                fs: Arc::clone(&options.fs),
                segment_size: options.segment_size,
                retain,
            };
            Log::open(dir.join(name), log_options)
        };
        let [output_dir, events_dir] = LOG_DIRS;
        let (output, output_report) = log(output_dir, options.output_retain)?;
        let (events, events_report) = log(events_dir, 0)?;
        let trimmed = output.trim().map_or(0, |trim| trim.to);
        let next = output.last_seq().max(events.last_seq()).max(trimmed) + 1;
        let shared = Arc::new(Shared {
            output,
            events,
            state: Mutex::new(State { next, lost: 0 }),
            sync_error: Mutex::new(None),
        });
        for report in [output_report, events_report] {
            if report.corrupt {
                let gap = Gap {
                    reason: GapReason::Corrupt,
                    from: 0,
                    to: 0,
                    bytes: report.truncated_bytes,
                };
                shared.write(Kind::Gap, &encode_gap(gap))?;
            }
        }
        let stop = Cancel::default();
        let syncer = match options.sync_interval {
            Some(every) => Some(spawn_syncer(Arc::clone(&shared), stop.clone(), every)?),
            None => None,
        };
        Ok(Self {
            dir: dir.to_owned(),
            options,
            shared,
            recovery: Recovery {
                output: output_report,
                events: events_report,
            },
            stop,
            syncer: Mutex::new(syncer),
            closed: Mutex::new(false),
        })
    }

    pub fn recovery(&self) -> Recovery {
        self.recovery
    }

    /// The number of the newest record, 0 when empty.
    pub fn last_seq(&self) -> u64 {
        lock(&self.shared.state).next - 1
    }

    /// Writes one record and returns its number. Hook and exit records are on disk when it
    /// returns; the rest is synced later. On error the record is not in the journal, except for
    /// [`Error::NotDurable`].
    pub fn append(&self, kind: Kind, payload: &[u8]) -> Result<u64, Error> {
        let seq = self.shared.write(kind, payload)?;
        if kind.durable() {
            self.shared
                .log_for(kind)
                .sync()
                .map_err(|cause| not_durable(seq, cause))?;
        }
        Ok(seq)
    }

    /// [`Session::append`] for the reader of a child process: while the disk is full it blocks
    /// and retries, so the caller stops reading and the child blocks on its own write, and
    /// nothing is lost. A cancel drops the record and counts it; the next append that succeeds
    /// is preceded by a disk gap.
    pub fn append_wait(&self, kind: Kind, payload: &[u8], cancel: &Cancel) -> Result<u64, Error> {
        let mut full = false;
        let written = self.until_disk_free(cancel, &mut full, || self.shared.write(kind, payload));
        let seq = written.inspect_err(|_| {
            if full {
                lock(&self.shared.state).lost += payload.len() as u64;
            }
        })?;
        if kind.durable() {
            let log = self.shared.log_for(kind);
            self.until_disk_free(cancel, &mut false, || log.sync())
                .map_err(|cause| not_durable(seq, cause))?;
        }
        Ok(seq)
    }

    /// Runs `operation` until it succeeds, repeating only on a full disk. `full` is set when a
    /// full disk was seen, so the caller knows a failure came of it.
    fn until_disk_free<T>(
        &self,
        cancel: &Cancel,
        full: &mut bool,
        mut operation: impl FnMut() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let waits = ExponentialBuilder::new()
            .with_min_delay(self.options.retry_initial)
            .with_max_delay(self.options.retry_max)
            .with_factor(2.0)
            .with_jitter()
            .without_max_times();
        let sleeper = cancel.clone();
        let on_pause = self.options.on_pause.as_deref();
        let result = (|| {
            if *full && cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let result = operation();
            if !*full && result.as_ref().is_err_and(Error::is_disk_full) {
                *full = true;
                if let Some(on_pause) = on_pause {
                    on_pause(true);
                }
            }
            result
        })
        .retry(waits)
        .sleep(move |time| {
            sleeper.wait(time);
        })
        .when(Error::is_disk_full)
        .call();
        if *full && let Some(on_pause) = on_pause {
            on_pause(false);
        }
        result
    }

    /// Syncs both logs.
    pub fn sync(&self) -> Result<(), Error> {
        self.shared.sync()
    }

    /// A reader of the records numbered `from` or above. When retention deleted output from
    /// there on, it carries a retention gap numbered as the newest lost record, in order among
    /// the ones that are left.
    pub fn read(&self, from: u64) -> Result<Reader, Error> {
        let from = from.max(1);
        let _state = lock(&self.shared.state);
        let output = self.shared.output.reader(from, true)?;
        let events = self.shared.events.reader(from, false)?;
        let gap = self
            .shared
            .output
            .trim()
            .filter(|trim| from <= trim.to)
            .map(|trim| Record {
                kind: Kind::Gap,
                seq: trim.to,
                payload: encode_gap(Gap {
                    reason: GapReason::Retention,
                    from: trim.from,
                    to: trim.to,
                    bytes: 0,
                }),
            });
        Ok(Reader::new(output, events, gap))
    }

    /// Stops the sync thread, syncs and closes both logs. Reports a failed sync the thread met
    /// earlier. A second call does nothing.
    pub fn close(&self) -> Result<(), Error> {
        let mut closed = lock(&self.closed);
        if *closed {
            return Ok(());
        }
        *closed = true;
        self.stop.cancel();
        let panicked = lock(&self.syncer)
            .take()
            .is_some_and(|syncer| syncer.join().is_err());
        let earlier = lock(&self.shared.sync_error).take();
        let logs = self.shared.close_logs();
        if panicked {
            return Err(io::Error::other("the sync thread panicked").into());
        }
        earlier.map_or(logs, Err)
    }

    /// Closes the session and deletes its journal.
    pub fn remove(&self) -> Result<(), Error> {
        let mut first = self.close();
        let fs = self.options.fs.as_ref();
        let mut delete = |path: &Path| {
            let removed = fs.remove(path).map_err(Error::from);
            if first.is_ok() {
                first = removed;
            }
        };
        for name in LOG_DIRS {
            let dir = self.dir.join(name);
            let Ok(entries) = fs.read_dir(&dir) else {
                continue;
            };
            for entry in entries {
                delete(&dir.join(entry));
            }
            delete(&dir);
        }
        delete(&self.dir);
        first
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // A caller that wants the failure calls `close`.
        drop(self.close());
    }
}

fn not_durable(seq: u64, cause: Error) -> Error {
    Error::NotDurable {
        seq,
        cause: Box::new(cause),
    }
}

fn spawn_syncer(shared: Arc<Shared>, stop: Cancel, every: Duration) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("journal-sync".to_owned())
        .spawn(move || {
            while !stop.wait(every) {
                match shared.sync() {
                    Ok(()) | Err(Error::Closed) => {}
                    Err(error) => *lock(&shared.sync_error) = Some(error),
                }
            }
        })
}

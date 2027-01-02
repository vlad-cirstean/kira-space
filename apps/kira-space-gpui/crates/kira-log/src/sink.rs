use kira_base::sync::unpoisoned;
use std::fmt::{self, Write as _};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use kira_base::clock::{Clock, SystemClock};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

const OFF: u8 = 0;
const ERROR: u8 = 1;
const WARN: u8 = 2;
const INFO: u8 = 3;
const DEBUG: u8 = 4;

static THRESHOLD: AtomicU8 = AtomicU8::new(INFO);

/// Takes Go's five values; another one changes nothing.
pub fn set_level(level: &str) {
    let threshold = match level {
        "off" => OFF,
        "error" => ERROR,
        "warn" => WARN,
        "info" => INFO,
        "debug" => DEBUG,
        _ => return,
    };
    THRESHOLD.store(threshold, Ordering::Relaxed);
}

/// The runner's log rolls over at this size.
pub const ROTATE_AT: u64 = 4 << 20;

/// Where a process's lines go.
#[derive(Clone, Debug)]
pub enum Target {
    /// `kira-<date>.log` in this folder.
    Daily(PathBuf),
    /// `path`, and `path` with `.1` appended once it passes `max` bytes.
    Rotating { path: PathBuf, max: u64 },
}

/// The log as a layer, for a program that composes it with one of its own.
pub fn layer(target: Target, dev: bool) -> io::Result<impl Layer<Registry> + Send + Sync> {
    Sink::new(target, dev, Arc::new(SystemClock))
}

/// Sets the process's one log, and stderr too in a dev build. A second call fails.
pub fn init(target: Target, dev: bool) -> io::Result<()> {
    let sink = layer(target, dev)?;
    tracing::subscriber::set_global_default(Registry::default().with(sink))
        .map_err(io::Error::other)
}

/// Logs each panic's thread, place and backtrace, then calls the hook there was before. Not its
/// message, which may hold values.
pub fn hook_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let thread = std::thread::current();
        let place = panic.location().map(ToString::to_string);
        tracing::error!(
            scope = "panic",
            thread = thread.name().unwrap_or("unnamed"),
            place = place.unwrap_or_default(),
            backtrace = %std::backtrace::Backtrace::force_capture(),
            "panic"
        );
        before(panic);
    }));
}

fn append(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
}

fn private_dir(dir: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

struct Daily {
    dir: PathBuf,
    date: String,
    file: Option<File>,
}

impl Daily {
    fn write(&mut self, date: &str, line: &str) {
        if self.date != date || self.file.is_none() {
            date.clone_into(&mut self.date);
            self.file = append(&self.dir.join(format!("kira-{date}.log"))).ok();
        }
        if let Some(file) = &mut self.file {
            file.write_all(line.as_bytes()).ok();
        }
    }
}

struct Rotating {
    path: PathBuf,
    max: u64,
    file: Option<File>,
    size: u64,
}

impl Rotating {
    fn open(&mut self) -> io::Result<()> {
        let file = append(&self.path)?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    /// Rotates before a write that would pass the limit, unless the file is empty. A failed
    /// rotation loses this line and the next one tries again.
    fn write(&mut self, line: &str) {
        if self.file.is_none() && self.open().is_err() {
            return;
        }
        let length = line.len() as u64;
        if self.size > 0 && self.size + length > self.max {
            let mut older = self.path.clone().into_os_string();
            older.push(".1");
            match fs::rename(&self.path, older) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return,
                _ => {}
            }
            self.file = None;
            if self.open().is_err() {
                return;
            }
        }
        if let Some(file) = &mut self.file
            && file.write_all(line.as_bytes()).is_ok()
        {
            self.size += length;
        }
    }
}

enum Out {
    Daily(Daily),
    Rotating(Rotating),
}

struct Sink {
    stderr: bool,
    clock: Arc<dyn Clock>,
    out: Mutex<Out>,
}

impl Sink {
    fn new(target: Target, stderr: bool, clock: Arc<dyn Clock>) -> io::Result<Self> {
        let out = match target {
            Target::Daily(dir) => {
                private_dir(&dir)?;
                Out::Daily(Daily {
                    dir,
                    date: String::new(),
                    file: None,
                })
            }
            Target::Rotating { path, max } => {
                if let Some(dir) = path.parent() {
                    private_dir(dir)?;
                }
                let mut out = Rotating {
                    path,
                    max,
                    file: None,
                    size: 0,
                };
                out.open()?;
                Out::Rotating(out)
            }
        };
        Ok(Self {
            stderr,
            clock,
            out: Mutex::new(out),
        })
    }

    /// A line that cannot be written is lost; it never fails a call.
    fn write(&self, date: &str, line: &str) {
        if self.stderr {
            io::stderr().write_all(line.as_bytes()).ok();
        }
        match &mut *unpoisoned(self.out.lock()) {
            Out::Daily(out) => out.write(date, line),
            Out::Rotating(out) => out.write(line),
        }
    }
}

#[derive(Default)]
struct Fields {
    message: String,
    rest: String,
}

impl Fields {
    fn add(&mut self, name: &str, value: &str) {
        if name == "message" {
            value.clone_into(&mut self.message);
        } else {
            self.rest.push(' ');
            self.rest.push_str(name);
            self.rest.push('=');
            quote(&mut self.rest, value);
        }
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.add(field.name(), value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.add(field.name(), &format!("{value:?}"));
    }
}

/// Quoted where `slog` quotes.
fn quote(line: &mut String, value: &str) {
    let plain = !value.is_empty()
        && value
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && c != '=' && c != '"');
    if plain {
        line.push_str(value);
    } else {
        // Writing to a string cannot fail.
        write!(line, "{value:?}").ok();
    }
}

impl<S: Subscriber> Layer<S> for Sink {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let metadata = event.metadata();
        let (rank, name) = match *metadata.level() {
            Level::ERROR => (ERROR, "ERROR"),
            Level::WARN => (WARN, "WARN"),
            Level::INFO => (INFO, "INFO"),
            Level::DEBUG => (DEBUG, "DEBUG"),
            Level::TRACE => return,
        };
        // Other libraries are heard only when something is wrong.
        let ours = metadata.target().starts_with("kira");
        if rank > THRESHOLD.load(Ordering::Relaxed) || (!ours && rank > WARN) {
            return;
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        let now = self.clock.now();
        let mut zone = now.strftime("%:z").to_string();
        if zone == "+00:00" {
            zone = "Z".into();
        }
        let mut line = format!(
            "time={}{zone} level={name} msg=",
            now.strftime("%Y-%m-%dT%H:%M:%S%.3f")
        );
        quote(&mut line, &fields.message);
        line.push_str(&fields.rest);
        line.push('\n');
        self.write(&now.strftime("%Y-%m-%d").to_string(), &line);
    }
}

#[cfg(test)]
mod tests {
    use jiff::ZonedDateTime;

    use super::*;

    /// The threshold is one for the process, so tests that log take this first.
    static THRESHOLD_LOCK: Mutex<()> = Mutex::new(());

    fn hold() -> std::sync::MutexGuard<'static, ()> {
        let guard = unpoisoned(THRESHOLD_LOCK.lock());
        set_level("info");
        guard
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kira-log-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        dir
    }

    struct Set(Mutex<ZonedDateTime>);

    impl Clock for Set {
        fn now(&self) -> ZonedDateTime {
            self.0.lock().unwrap().clone()
        }

        fn instant(&self) -> std::time::Instant {
            unreachable!("the log reads no instant")
        }
    }

    #[test]
    fn a_new_day_opens_a_new_file() {
        let _lock = hold();
        let dir = scratch("day");
        let at = |text: &str| text.parse::<ZonedDateTime>().unwrap();
        let clock = Arc::new(Set(Mutex::new(at("2026-12-31T23:59:59.5+00:00[UTC]"))));
        let sink = Sink::new(Target::Daily(dir.clone()), false, clock.clone()).unwrap();
        tracing::subscriber::with_default(Registry::default().with(sink), || {
            tracing::info!(scope = "test", "first line");
            *clock.0.lock().unwrap() = at("2027-01-01T00:00:01+00:00[UTC]");
            tracing::info!(scope = "test", "second");
            tracing::debug!(scope = "test", "below the threshold");
        });
        let read = |date: &str| std::fs::read_to_string(dir.join(format!("kira-{date}.log")));
        assert_eq!(
            read("2026-12-31").unwrap(),
            "time=2026-12-31T23:59:59.500Z level=INFO msg=\"first line\" scope=test\n"
        );
        assert_eq!(
            read("2027-01-01").unwrap(),
            "time=2027-01-01T00:00:01.000Z level=INFO msg=second scope=test\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The lines logged while `run` runs.
    fn logged(name: &str, run: impl FnOnce()) -> String {
        let dir = scratch(name);
        let path = dir.join("runner.log");
        let target = Target::Rotating {
            path: path.clone(),
            max: ROTATE_AT,
        };
        let sink = Sink::new(target, false, Arc::new(SystemClock)).unwrap();
        tracing::subscriber::with_default(Registry::default().with(sink), run);
        let text = fs::read_to_string(path).unwrap();
        fs::remove_dir_all(dir).unwrap();
        text
    }

    #[test]
    fn set_level_takes_effect() {
        let _lock = hold();
        let text = logged("level", || {
            set_level("debug");
            tracing::debug!("debug line");
            set_level("off");
            tracing::error!("error line");
        });
        assert!(text.contains("debug line"), "{text}");
        assert!(!text.contains("error line"), "{text}");
    }

    /// `rmcp` logs whole messages, tool arguments included, below `warn`.
    #[test]
    fn no_level_lowers_the_cap_on_rmcp() {
        let _lock = hold();
        let text = logged("rmcp", || {
            set_level("debug");
            tracing::info!(target: "rmcp::service", "secret info");
            tracing::debug!(target: "rmcp::service", "secret debug");
            tracing::trace!(target: "rmcp::transport::streamable_http_server::tower", "secret trace");
            tracing::info!(target: "rmcp", "secret root");
            tracing::warn!(target: "rmcp::service", "heard");
        });
        assert!(!text.contains("secret"), "{text}");
        assert!(text.contains("msg=heard"), "{text}");
    }

    #[test]
    fn unrecognized_level_changes_nothing() {
        let _lock = hold();
        set_level("debug");
        set_level("bogus");
        assert_eq!(THRESHOLD.load(Ordering::Relaxed), DEBUG);
    }

    #[test]
    fn rotates_at_the_limit_with_an_existing_file() {
        let dir = scratch("rotate");
        private_dir(&dir).unwrap();
        let path = dir.join("runner.log");
        let older = dir.join("runner.log.1");
        fs::write(&path, "0123456\n").unwrap();
        let target = Target::Rotating {
            path: path.clone(),
            max: 10,
        };
        let sink = Sink::new(target, false, Arc::new(SystemClock)).unwrap();
        // Fits exactly, then passes the limit.
        sink.write("", "a\n");
        sink.write("", "b\n");
        assert_eq!(fs::read_to_string(&older).unwrap(), "0123456\na\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "b\n");
        // A line longer than the limit still goes into an empty file, and only one older is kept.
        sink.write("", "a line past it\n");
        assert_eq!(fs::read_to_string(&older).unwrap(), "b\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "a line past it\n");
        fs::remove_dir_all(dir).unwrap();
    }
}

//! The backend's log: `tracing` records as `slog` text lines in a file of the day, as the Go
//! backend writes them. Records hold no arguments, results or error details.

use std::fmt::{self, Write as _};
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

use crate::clock::{Clock, SystemClock};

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

/// Sets the process's one log: `kira-<date>.log` in `dir`, and stderr too in a dev build. A second
/// call fails.
pub fn init(dir: impl Into<PathBuf>, dev: bool) -> io::Result<()> {
    let sink = Sink::new(dir.into(), dev, Arc::new(SystemClock))?;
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

struct Day {
    date: String,
    file: Option<File>,
}

struct Sink {
    dir: PathBuf,
    stderr: bool,
    clock: Arc<dyn Clock>,
    day: Mutex<Day>,
}

impl Sink {
    fn new(dir: PathBuf, stderr: bool, clock: Arc<dyn Clock>) -> io::Result<Self> {
        DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        Ok(Self {
            dir,
            stderr,
            clock,
            day: Mutex::new(Day {
                date: String::new(),
                file: None,
            }),
        })
    }

    /// A line that cannot be written is lost; it never fails a call.
    fn write(&self, date: &str, line: &str) {
        if self.stderr {
            io::stderr().write_all(line.as_bytes()).ok();
        }
        let mut day = self.day.lock().unwrap_or_else(PoisonError::into_inner);
        if day.date != date || day.file.is_none() {
            date.clone_into(&mut day.date);
            day.file = OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(self.dir.join(format!("kira-{date}.log")))
                .ok();
        }
        if let Some(file) = &mut day.file {
            file.write_all(line.as_bytes()).ok();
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
        let dir = std::env::temp_dir().join(format!("kira-log-{}", std::process::id()));
        let at = |text: &str| text.parse::<ZonedDateTime>().unwrap();
        let clock = Arc::new(Set(Mutex::new(at("2026-12-31T23:59:59.5+00:00[UTC]"))));
        let sink = Sink::new(dir.clone(), false, clock.clone()).unwrap();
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
}

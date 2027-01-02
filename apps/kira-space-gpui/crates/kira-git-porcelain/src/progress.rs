//! Git's progress lines on standard error.

use std::time::{Duration, Instant};

use kira_base::clock::Clock;

use crate::path::wire_text;

/// One decoded line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub phase: String,
    pub percent: Option<i64>,
    pub done: Option<i64>,
    pub total: Option<i64>,
    /// The line came from the other side (`remote: `).
    pub remote: bool,
}

/// An unterminated line past this is dropped, so a later line still decodes.
pub const MAX_BUFFERED_LINE: usize = 64 * 1024;

/// Decodes the stream piece by piece; only an unfinished last line is kept.
#[derive(Debug, Default)]
pub struct ProgressParser {
    held: Vec<u8>,
}

impl ProgressParser {
    pub fn push(&mut self, chunk: &[u8], mut emit: impl FnMut(Progress)) {
        self.held.extend_from_slice(chunk);
        let mut start = 0;
        while let Some(at) = self.held[start..]
            .iter()
            .position(|&b| matches!(b, b'\r' | b'\n'))
        {
            if let Some(progress) = line(&self.held[start..start + at]) {
                emit(progress);
            }
            start += at + 1;
        }
        self.held.drain(..start);
        if self.held.len() > MAX_BUFFERED_LINE {
            self.held = Vec::new();
        }
    }
}

/// `None` for a line that is no progress.
fn line(raw: &[u8]) -> Option<Progress> {
    let (remote, raw) = match raw.strip_prefix(b"remote: ") {
        Some(rest) => (true, rest),
        None => (false, raw),
    };
    let text = wire_text(raw);
    // Git pads `remote: ` lines to a fixed column.
    let text = text.trim_end_matches(' ');
    // Each `:` may end the phase; the first one that a figure follows correctly wins.
    text.match_indices(':').find_map(|(at, _)| {
        let rest = &text[at + 1..];
        let value = rest.trim_start();
        if at == 0 || value.len() == rest.len() {
            return None;
        }
        counts(value).map(|(percent, done, total)| Progress {
            phase: text[..at].to_owned(),
            percent,
            done,
            total,
            remote,
        })
    })
}

type Counts = (Option<i64>, Option<i64>, Option<i64>);

/// `<n>% (<done>/<total>)` with any tail, or exactly `<done>, done.`.
fn counts(value: &str) -> Option<Counts> {
    let Some((percent, rest)) = value.split_once("% (") else {
        let done = value.strip_suffix(", done.")?;
        digits(done)?;
        return Some((None, done.parse().ok(), None));
    };
    let (done, rest) = rest.split_once('/')?;
    let (total, _) = rest.split_once(')')?;
    digits(percent)?;
    digits(done)?;
    digits(total)?;
    Some((percent.parse().ok(), done.parse().ok(), total.parse().ok()))
}

fn digits(text: &str) -> Option<()> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).then_some(())
}

/// Passes a percentage at most once per `every`; lines without one and 100% always pass.
#[derive(Debug)]
pub struct Throttle {
    every: Duration,
    last: Option<Instant>,
}

impl Throttle {
    pub fn new(every: Duration) -> Self {
        Self { every, last: None }
    }

    pub fn passes(&mut self, progress: &Progress, clock: &dyn Clock) -> bool {
        if progress.percent.is_none_or(|p| p >= 100) {
            return true;
        }
        let now = clock.instant();
        let due = self
            .last
            .is_none_or(|last| now.duration_since(last) >= self.every);
        if due {
            self.last = Some(now);
        }
        due
    }
}

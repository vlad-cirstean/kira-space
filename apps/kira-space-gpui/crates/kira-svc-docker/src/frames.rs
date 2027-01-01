//! Raw log chunks as lines.

use kira_process::lines::Lines;
use kira_wire::docker::LogLine;

const MAX_LINE: usize = 64 * 1024;
const TRUNCATED: &str = "…";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Stdout,
    Stderr,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        }
    }
}

/// Partial lines are kept per stream, one trailing CR is cut, a line past 64 KiB is cut short, and
/// a time stamp in front is split off.
pub struct Framer {
    timestamps: bool,
    partial: [Lines; 2],
}

impl Framer {
    pub fn new(timestamps: bool) -> Self {
        Self {
            timestamps,
            partial: [Lines::new(MAX_LINE), Lines::new(MAX_LINE)],
        }
    }

    pub fn write(&mut self, source: Source, chunk: &[u8], out: &mut Vec<LogLine>) {
        let timestamps = self.timestamps;
        self.partial[source as usize].write(chunk, |raw, cut| {
            out.push(line(source, raw, timestamps, cut));
        });
    }

    /// The lines still open, at the stream's end.
    pub fn flush(&mut self, out: &mut Vec<LogLine>) {
        let timestamps = self.timestamps;
        for source in [Source::Stdout, Source::Stderr] {
            self.partial[source as usize].flush(|raw, cut| {
                out.push(line(source, raw, timestamps, cut));
            });
        }
    }
}

fn line(source: Source, mut raw: &[u8], timestamps: bool, truncated: bool) -> LogLine {
    raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    let mut ts = String::new();
    if timestamps
        && let Some(space) = raw.iter().position(|byte| *byte == b' ')
        && space > 0
        && let Ok(stamp) = std::str::from_utf8(&raw[..space])
        && kira_base::time::parse_iso(stamp).is_ok()
    {
        stamp.clone_into(&mut ts);
        raw = &raw[space + 1..];
    }
    let mut text = String::from_utf8_lossy(raw).into_owned();
    if truncated {
        text.push_str(TRUNCATED);
    }
    LogLine {
        stream: source.name().to_owned(),
        ts,
        text,
    }
}

//! Raw log chunks as lines.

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

#[derive(Default)]
struct Partial {
    bytes: Vec<u8>,
    /// Dropping the rest of an over-long line.
    skipping: bool,
}

/// Partial lines are kept per stream, one trailing CR is cut, a line past 64 KiB is cut short, and
/// a time stamp in front is split off.
pub struct Framer {
    timestamps: bool,
    partial: [Partial; 2],
}

impl Framer {
    pub fn new(timestamps: bool) -> Self {
        Self {
            timestamps,
            partial: Default::default(),
        }
    }

    pub fn write(&mut self, source: Source, mut chunk: &[u8], out: &mut Vec<LogLine>) {
        let timestamps = self.timestamps;
        let partial = &mut self.partial[source as usize];
        while !chunk.is_empty() {
            let newline = chunk.iter().position(|byte| *byte == b'\n');
            let head = &chunk[..newline.unwrap_or(chunk.len())];
            if !partial.skipping {
                partial.bytes.extend_from_slice(head);
                if partial.bytes.len() > MAX_LINE {
                    out.push(line(source, &partial.bytes[..MAX_LINE], timestamps, true));
                    partial.bytes = Vec::new();
                    partial.skipping = true;
                }
            }
            let Some(newline) = newline else {
                break;
            };
            if partial.skipping {
                partial.skipping = false;
            } else {
                out.push(line(source, &partial.bytes, timestamps, false));
                partial.bytes.clear();
            }
            chunk = &chunk[newline + 1..];
        }
    }

    /// The lines still open, at the stream's end.
    pub fn flush(&mut self, out: &mut Vec<LogLine>) {
        for source in [Source::Stdout, Source::Stderr] {
            let bytes = std::mem::take(&mut self.partial[source as usize].bytes);
            if !bytes.is_empty() {
                out.push(line(source, &bytes, self.timestamps, false));
            }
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

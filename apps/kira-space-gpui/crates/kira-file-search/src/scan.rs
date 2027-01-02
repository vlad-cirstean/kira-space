//! The search: one walker, a reader per core, and the caller's thread collecting.

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use kira_base::sync::lock;
use kira_files::{FileError, FileKind, Flow, Service, WalkOptions};
use tokio_util::sync::CancellationToken;

use crate::pattern::Pattern;
use crate::preview;
use crate::query::{FileMatches, Match, Query, SearchError, Stats};
use crate::utf16;

pub const MAX_MATCHES: usize = 10_000;
pub const MAX_MATCHES_PER_FILE: usize = 500;
/// The viewer's cap: a match it cannot open is no use.
const MAX_FILE_BYTES: u64 = 8 << 20;
const SNIFF_BYTES: u64 = 8 << 10;
/// A longer line means minified content: the file is skipped.
const MAX_LINE_BYTES: usize = 1 << 20;
const STOP_BYTES: usize = 1 << 20;

enum Scanned {
    Skipped,
    Read(Vec<Match>, bool),
}

/// Refuses a query `search` would refuse.
pub fn validate(query: &Query) -> Result<(), SearchError> {
    Pattern::new(query).map(drop)
}

/// Hands each matching file to `on_file`, on the calling thread and in the order the reads end.
/// Blocks until the tree is read, `cancel` fires or [`MAX_MATCHES`] is reached; the last two are
/// no errors.
pub fn search(
    files: &Service,
    query: &Query,
    cancel: &CancellationToken,
    mut on_file: impl FnMut(FileMatches),
) -> Result<Stats, SearchError> {
    let pattern = Pattern::new(query)?;
    let stop = AtomicBool::new(false);
    let stopped = || stop.load(Ordering::Relaxed) || cancel.is_cancelled();
    let mut stats = Stats::default();

    let walked = thread::scope(|scope| {
        // No buffer: the walk never runs ahead of the readers.
        let (paths, next) = sync_channel::<PathBuf>(0);
        let (results, collected) = sync_channel(0);
        let next = std::sync::Arc::new(Mutex::new(next));
        let readers = thread::available_parallelism().map_or(1, |n| n.get());
        for _ in 0..readers {
            let (next, results) = (next.clone(), results.clone());
            let (pattern, stopped) = (pattern.clone(), &stopped);
            scope.spawn(move || read_files(files, pattern, &next, &results, stopped));
        }
        drop(results);
        let walker = scope.spawn(|| walk(files, paths, &stopped));

        // After a stop the rest is drained, so that no reader stays blocked.
        for (path, scanned) in collected {
            if stats.truncated || cancel.is_cancelled() {
                continue;
            }
            stats.files_scanned += 1;
            let Scanned::Read(matches, truncated) = scanned else {
                stats.files_skipped += 1;
                continue;
            };
            if matches.is_empty() {
                continue;
            }
            stats.files_matched += 1;
            stats.matches += matches.len();
            on_file(FileMatches {
                path: path.to_string_lossy().into_owned(),
                matches,
                truncated,
            });
            if stats.matches >= MAX_MATCHES {
                stats.truncated = true;
                stop.store(true, Ordering::Relaxed);
            }
        }
        walker
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    });

    if !stats.truncated && !cancel.is_cancelled() {
        walked?;
    }
    Ok(stats)
}

fn walk(
    files: &Service,
    paths: SyncSender<PathBuf>,
    stopped: &impl Fn() -> bool,
) -> Result<(), FileError> {
    let options = WalkOptions {
        skip_unreadable: true,
        ..WalkOptions::default()
    };
    files.walk(Path::new("."), &options, |entry| {
        let done = stopped()
            || (entry.info.kind != FileKind::Dir && paths.send(entry.name.into()).is_err());
        Ok(if done { Flow::SkipAll } else { Flow::Continue })
    })
}

fn read_files(
    files: &Service,
    pattern: Pattern,
    next: &Mutex<Receiver<PathBuf>>,
    results: &SyncSender<(PathBuf, Scanned)>,
    stopped: &impl Fn() -> bool,
) {
    let mut buffer = Vec::new();
    loop {
        let Ok(path) = lock(next).recv() else {
            return;
        };
        // Keep receiving after a stop: the walker may be waiting to send.
        if stopped() {
            continue;
        }
        let scanned = scan(files, &path, &pattern, &mut buffer, stopped);
        // The collector is gone only when its callback panicked.
        if results.send((path, scanned)).is_err() {
            continue;
        }
    }
}

fn scan(
    files: &Service,
    path: &Path,
    pattern: &Pattern,
    buffer: &mut Vec<u8>,
    stopped: &impl Fn() -> bool,
) -> Scanned {
    // Size and kind before the open: opening a pipe blocks.
    let Ok(info) = files.stat(path) else {
        return Scanned::Skipped;
    };
    if info.kind != FileKind::File || info.size > MAX_FILE_BYTES {
        return Scanned::Skipped;
    }
    let Ok((file, _)) = files.open(path) else {
        return Scanned::Skipped;
    };
    if read_text(file, buffer).is_none() {
        return Scanned::Skipped;
    }
    find_in(buffer, pattern, stopped)
}

/// The content into `buffer`; `None` for a binary or unreadable file.
fn read_text(file: File, buffer: &mut Vec<u8>) -> Option<()> {
    buffer.clear();
    let mut head = file.take(SNIFF_BYTES);
    head.read_to_end(buffer).ok()?;
    if memchr::memchr(0, buffer).is_some() {
        return None;
    }
    let mut rest = head.into_inner().take(MAX_FILE_BYTES - buffer.len() as u64);
    rest.read_to_end(buffer).ok()?;
    Some(())
}

/// A stop is seen every `STOP_BYTES`; the file then counts as skipped, which no stopped run
/// reports.
fn find_in(content: &[u8], pattern: &Pattern, stopped: &impl Fn() -> bool) -> Scanned {
    let mut matches = Vec::new();
    let (mut read, mut check_at) = (0, STOP_BYTES);
    let mut lines = content.split(|b| *b == b'\n').enumerate().peekable();
    while let Some((index, line)) = lines.next() {
        // What follows the last newline is a line only when it holds something.
        if line.is_empty() && lines.peek().is_none() {
            break;
        }
        if line.len() >= MAX_LINE_BYTES {
            return Scanned::Skipped;
        }
        read += line.len() + 1;
        if read >= check_at {
            if stopped() {
                return Scanned::Skipped;
            }
            check_at = read + STOP_BYTES;
        }
        // Two, as Go: its line scanner drops one and the search another.
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let found = pattern.on_line(line, MAX_MATCHES_PER_FILE - matches.len());
        // A NUL past the sniffed head drops the whole file.
        if !found.is_empty() && memchr::memchr(0, line).is_some() {
            return Scanned::Skipped;
        }
        for (start, end) in found {
            let preview = preview::cut(line, start, end);
            matches.push(Match {
                line: index + 1,
                column: utf16::units(&line[..start]) + 1,
                end_column: utf16::units(&line[..end]) + 1,
                preview: preview.text,
                preview_match_start: preview.match_start,
                preview_match_end: preview.match_end,
                truncated_start: preview.truncated_start,
                truncated_end: preview.truncated_end,
            });
        }
        if matches.len() >= MAX_MATCHES_PER_FILE {
            return Scanned::Read(matches, true);
        }
    }
    Scanned::Read(matches, false)
}

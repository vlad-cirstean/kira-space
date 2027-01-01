//! One segmented append-only log. A segment is `<first>.seg` while it takes appends and
//! `<first>-<last>.seg` once sealed, so a sealed segment cut at a record boundary shows.

use kira_base::sync::lock;
use std::ffi::OsStr;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::record::{self, Decoded};
use crate::{Error, File, Fs, Kind, MAX_PAYLOAD, Open, Record};

pub(crate) const DEFAULT_SEGMENT_SIZE: u64 = 4 << 20;

const SEG_EXT: &str = ".seg";
const TRIM_FILE: &str = "trim";
const TRIM_TMP: &str = "trim.tmp";
const TRIM_LEN: usize = 20;
const READ_BUFFER: usize = 64 << 10;

#[derive(Clone)]
pub(crate) struct LogOptions {
    pub(crate) fs: Arc<dyn Fs>,
    pub(crate) segment_size: u64,
    /// Keeps at least this many bytes of the newest segments; older ones are deleted whole.
    /// 0 keeps everything.
    pub(crate) retain: u64,
}

/// The range of numbers retention deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trim {
    pub(crate) from: u64,
    pub(crate) to: u64,
}

/// What recovery did to one log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecoverReport {
    /// Bytes cut: torn tails and dropped corrupt remainders.
    pub truncated_bytes: u64,
    /// A segment ended early on a bad record that was not a torn tail.
    pub corrupt: bool,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    /// The number in the file name: the first record's when the segment was made.
    named: u64,
    /// The last number in the file name, 0 while unsealed.
    sealed: u64,
    /// The first and last record numbers, 0 while empty.
    first: u64,
    last: u64,
    size: u64,
}

impl Segment {
    fn new(named: u64, sealed: u64) -> Self {
        Self {
            named,
            sealed,
            first: 0,
            last: 0,
            size: 0,
        }
    }

    fn name(&self) -> String {
        match self.sealed {
            0 => format!("{:020}{SEG_EXT}", self.named),
            sealed => format!("{:020}-{sealed:020}{SEG_EXT}", self.named),
        }
    }

    fn parse(name: &OsStr) -> Option<Self> {
        let base = name.to_str()?.strip_suffix(SEG_EXT)?;
        let number = |text: &str| {
            let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| text.parse::<u64>().ok()).flatten()
        };
        match base.split_once('-') {
            None => Some(Self::new(number(base)?, 0)),
            Some((named, sealed)) => {
                let sealed = number(sealed).filter(|&sealed| sealed != 0)?;
                Some(Self::new(number(named)?, sealed))
            }
        }
    }
}

struct Inner {
    segments: Vec<Segment>,
    /// Appends to the last segment; none until the first rotate.
    active: Option<Box<dyn File>>,
    last: u64,
    dirty: bool,
    trim: Option<Trim>,
    retention_error: Option<Error>,
    /// Set for good: a failed rollback leaves the tail in an unknown state.
    rollback_failed: Option<String>,
    closed: bool,
    buffer: Vec<u8>,
}

/// One append-only segmented log. The caller picks the numbers, which must increase.
pub(crate) struct Log {
    dir: PathBuf,
    options: LogOptions,
    inner: Mutex<Inner>,
}

impl Log {
    /// Opens or makes the log in `dir` and recovers it: records up to the last valid checksum
    /// are kept, a torn tail is cut, and a record that fails mid-file ends its segment there.
    pub(crate) fn open(
        dir: PathBuf,
        mut options: LogOptions,
    ) -> Result<(Self, RecoverReport), Error> {
        if options.segment_size == 0 {
            options.segment_size = DEFAULT_SEGMENT_SIZE;
        }
        let fs = Arc::clone(&options.fs);
        fs.create_dir_all(&dir)?;
        let mut inner = Inner {
            segments: Vec::new(),
            active: None,
            last: 0,
            dirty: false,
            trim: read_trim(fs.as_ref(), &dir),
            retention_error: None,
            rollback_failed: None,
            closed: false,
            buffer: Vec::new(),
        };
        let mut report = RecoverReport::default();
        let names = segment_names(fs.as_ref(), &dir)?;
        let count = names.len();
        let mut dir_changed = false;
        for (index, segment) in names.into_iter().enumerate() {
            let is_last = index + 1 == count;
            let path = dir.join(segment.name());
            let (segment, found) = scan(fs.as_ref(), &dir, segment, inner.last, is_last)?;
            dir_changed |= found.truncated_bytes > 0 || found.corrupt;
            report.truncated_bytes += found.truncated_bytes;
            report.corrupt |= found.corrupt;
            if segment.size == 0 {
                // A sealed segment is never empty, so an empty one before the last lost its
                // records.
                report.corrupt |= !is_last || segment.sealed != 0;
                dir_changed = true;
                fs.remove(&path)?;
                continue;
            }
            inner.last = segment.last;
            inner.segments.push(segment);
        }
        if dir_changed {
            fs.sync_dir(&dir)?;
        }
        // Finishes a retention pass cut short between the trim write and the deletes.
        if let Some(trim) = inner.trim {
            while let Some(oldest) = inner.segments.first()
                && oldest.last <= trim.to
            {
                fs.remove(&dir.join(oldest.name()))?;
                inner.segments.remove(0);
            }
        }
        if let Some(tail) = inner.segments.last()
            && tail.sealed == 0
        {
            inner.active = Some(fs.open(&dir.join(tail.name()), Open::Append)?);
        }
        let log = Self {
            dir,
            options,
            inner: Mutex::new(inner),
        };
        Ok((log, report))
    }

    /// Writes one record. On a write error the partial record is cut away, so the call can be
    /// repeated with the same record.
    pub(crate) fn append(&self, kind: Kind, seq: u64, payload: &[u8]) -> Result<(), Error> {
        if payload.len() > MAX_PAYLOAD {
            return Err(Error::TooLarge);
        }
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        if inner.closed {
            return Err(Error::Closed);
        }
        if let Some(why) = &inner.rollback_failed {
            return Err(Error::Rollback(why.clone()));
        }
        if seq <= inner.last {
            return Err(Error::Seq);
        }
        inner.buffer.clear();
        record::append(&mut inner.buffer, kind, seq, payload);
        let length = inner.buffer.len() as u64;
        let full = inner
            .segments
            .last()
            .is_some_and(|tail| tail.size > 0 && tail.size + length > self.options.segment_size);
        let rotated = inner.active.is_none() || full;
        if rotated {
            self.rotate(inner, seq)?;
        }
        let (Some(file), Some(tail)) = (inner.active.as_mut(), inner.segments.last_mut()) else {
            return Err(Error::Closed);
        };
        if let Err(error) = file.write_all(&inner.buffer) {
            if let Err(cut) = file.truncate(tail.size) {
                inner.rollback_failed = Some(format!("after {error}: {cut}"));
            }
            return Err(error.into());
        }
        if tail.first == 0 {
            tail.first = seq;
        }
        tail.last = seq;
        tail.size += length;
        inner.last = seq;
        inner.dirty = true;
        if rotated {
            inner.retention_error = self.enforce_retention(inner).err();
        }
        Ok(())
    }

    /// Seals the active segment and starts one named after `seq`.
    fn rotate(&self, inner: &mut Inner, seq: u64) -> Result<(), Error> {
        let fs = self.options.fs.as_ref();
        if let Some(mut file) = inner.active.take() {
            inner.dirty = false;
            file.sync()?;
        }
        if let Some(tail) = inner.segments.last_mut()
            && tail.sealed == 0
            && tail.last != 0
        {
            let old = self.dir.join(tail.name());
            tail.sealed = tail.last;
            if let Err(error) = fs.rename(&old, &self.dir.join(tail.name())) {
                tail.sealed = 0;
                return Err(error.into());
            }
        }
        let next = Segment::new(seq, 0);
        let file = fs.open(&self.dir.join(next.name()), Open::CreateAppend)?;
        fs.sync_dir(&self.dir)?;
        inner.active = Some(file);
        inner.segments.push(next);
        Ok(())
    }

    /// Deletes the oldest whole segments while the rest still holds `retain` bytes. The trim
    /// record is durable before any delete, so a reader never misses the loss.
    fn enforce_retention(&self, inner: &mut Inner) -> Result<(), Error> {
        let retain = self.options.retain;
        if retain == 0 {
            return Ok(());
        }
        let mut total: u64 = inner.segments.iter().map(|segment| segment.size).sum();
        let mut cut = 0;
        while cut + 1 < inner.segments.len() && total - inner.segments[cut].size >= retain {
            total -= inner.segments[cut].size;
            cut += 1;
        }
        let Some(newest_cut) = cut.checked_sub(1) else {
            return Ok(());
        };
        let trim = Trim {
            from: inner.trim.map_or(inner.segments[0].first, |trim| trim.from),
            to: inner.segments[newest_cut].last,
        };
        self.write_trim(trim)?;
        inner.trim = Some(trim);
        for _ in 0..cut {
            self.options
                .fs
                .remove(&self.dir.join(inner.segments[0].name()))?;
            inner.segments.remove(0);
        }
        Ok(self.options.fs.sync_dir(&self.dir)?)
    }

    fn write_trim(&self, trim: Trim) -> Result<(), Error> {
        let fs = self.options.fs.as_ref();
        let mut bytes = Vec::with_capacity(TRIM_LEN);
        bytes.extend_from_slice(&trim.from.to_be_bytes());
        bytes.extend_from_slice(&trim.to.to_be_bytes());
        let sum = crc32c::crc32c(&bytes);
        bytes.extend_from_slice(&sum.to_be_bytes());
        let tmp = self.dir.join(TRIM_TMP);
        let mut file = fs.open(&tmp, Open::Replace)?;
        file.write_all(&bytes)?;
        file.sync()?;
        drop(file);
        fs.rename(&tmp, &self.dir.join(TRIM_FILE))?;
        Ok(fs.sync_dir(&self.dir)?)
    }

    /// Syncs the active segment if it holds unsynced records. Also reports an earlier retention
    /// failure, once.
    pub(crate) fn sync(&self) -> Result<(), Error> {
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        if inner.closed {
            return Err(Error::Closed);
        }
        if inner.dirty
            && let Some(file) = inner.active.as_mut()
        {
            file.sync()?;
            inner.dirty = false;
        }
        inner.retention_error.take().map_or(Ok(()), Err)
    }

    /// The number of the newest record, 0 when empty.
    pub(crate) fn last_seq(&self) -> u64 {
        lock(&self.inner).last
    }

    pub(crate) fn trim(&self) -> Option<Trim> {
        lock(&self.inner).trim
    }

    pub(crate) fn close(&self) -> Result<(), Error> {
        let mut inner = lock(&self.inner);
        inner.closed = true;
        if let Some(mut file) = inner.active.take() {
            file.sync()?;
        }
        Ok(())
    }

    /// A reader of the records numbered `from` or above, as of this call. With `eager` every
    /// segment it needs is opened now, so a later retention delete cannot take one away.
    pub(crate) fn reader(&self, from: u64, eager: bool) -> Result<LogReader, Error> {
        let inner = lock(&self.inner);
        if inner.closed {
            return Err(Error::Closed);
        }
        let mut parts = Vec::new();
        for &segment in &inner.segments {
            if segment.last != 0 && segment.last < from {
                continue;
            }
            let file = if eager {
                open_if_present(self.options.fs.as_ref(), &self.dir.join(segment.name()))?
            } else {
                None
            };
            parts.push((segment, file));
        }
        Ok(LogReader {
            fs: Arc::clone(&self.options.fs),
            dir: self.dir.clone(),
            parts: parts.into_iter(),
            current: None,
            from,
            failed: None,
        })
    }
}

fn open_if_present(fs: &dyn Fs, path: &Path) -> io::Result<Option<Box<dyn File>>> {
    match fs.open(path, Open::Read) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The segments in `dir`, oldest first. Removes a trim file left half written.
fn segment_names(fs: &dyn Fs, dir: &Path) -> io::Result<Vec<Segment>> {
    let mut segments = Vec::new();
    for name in fs.read_dir(dir)? {
        if let Some(segment) = Segment::parse(&name) {
            segments.push((name, segment));
        } else if name == TRIM_TMP {
            fs.remove(&dir.join(name))?;
        }
    }
    // The zero-padded first number leads, so the order of the names is the order of numbers.
    segments.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(segments.into_iter().map(|(_, segment)| segment).collect())
}

/// Checks one segment and cuts it at the first bad record. A bad record at the very end of the
/// last segment is a torn tail; anywhere else it is corruption.
fn scan(
    fs: &dyn Fs,
    dir: &Path,
    mut segment: Segment,
    mut previous: u64,
    is_last: bool,
) -> Result<(Segment, RecoverReport), Error> {
    let path = dir.join(segment.name());
    let mut report = RecoverReport::default();
    let size = fs.file_len(&path)?;
    let mut file = fs.open(&path, Open::ReadWrite)?;
    let mut input = BufReader::with_capacity(READ_BUFFER, &mut file);
    let mut offset = 0;
    // Whether the first record that fails is a torn tail.
    let bad = loop {
        match record::decode(&mut input, size - offset)? {
            Decoded::End => break None,
            Decoded::Torn => break Some(true),
            Decoded::Bad(length) => break Some(length > 0 && offset + length >= size),
            Decoded::Record(record, length) => {
                if record.seq <= previous {
                    break Some(false);
                }
                if segment.first == 0 {
                    segment.first = record.seq;
                }
                segment.last = record.seq;
                previous = record.seq;
                offset += length;
            }
        }
    };
    segment.size = size;
    if let Some(torn) = bad {
        report.corrupt = !is_last || segment.sealed != 0 || !torn;
        report.truncated_bytes = size - offset;
        file.truncate(offset)?;
        file.sync()?;
        segment.size = offset;
    }
    drop(file);
    if segment.sealed != 0 && segment.size > 0 && segment.last != segment.sealed {
        // Cut at a record boundary: the seal still names the old last number.
        report.corrupt = true;
        segment.sealed = segment.last;
        fs.rename(&path, &dir.join(segment.name()))?;
    }
    Ok((segment, report))
}

/// The trim record, or none when it is absent or fails its check.
fn read_trim(fs: &dyn Fs, dir: &Path) -> Option<Trim> {
    let file = fs.open(&dir.join(TRIM_FILE), Open::Read).ok()?;
    let mut bytes = Vec::new();
    file.take(64).read_to_end(&mut bytes).ok()?;
    let bytes: [u8; TRIM_LEN] = bytes.try_into().ok()?;
    let (body, sum) = bytes.split_last_chunk::<4>()?;
    if crc32c::crc32c(body) != u32::from_be_bytes(*sum) {
        return None;
    }
    let (from, to) = body.split_first_chunk::<8>()?;
    Some(Trim {
        from: u64::from_be_bytes(*from),
        to: u64::from_be_bytes(to.try_into().ok()?),
    })
}

/// Streams one log's records, as of the reader's creation.
pub(crate) struct LogReader {
    fs: Arc<dyn Fs>,
    dir: PathBuf,
    /// The segments still to read, their sizes the limits at creation.
    parts: std::vec::IntoIter<(Segment, Option<Box<dyn File>>)>,
    current: Option<(BufReader<Box<dyn File>>, u64)>,
    from: u64,
    /// A failed read is answered again: going on would pass a loss off as the end.
    failed: Option<(io::ErrorKind, String)>,
}

impl LogReader {
    /// The next record, or none at the end. A segment that ends on a bad record ends there:
    /// recovery has cut such segments, so this is the live tail.
    pub(crate) fn next_record(&mut self) -> Result<Option<Record>, Error> {
        if let Some((kind, message)) = &self.failed {
            return Err(io::Error::new(*kind, message.clone()).into());
        }
        self.advance().map_err(|error| {
            self.failed = Some((error.kind(), error.to_string()));
            error.into()
        })
    }

    fn advance(&mut self) -> io::Result<Option<Record>> {
        loop {
            let Some((input, remaining)) = &mut self.current else {
                let Some((segment, file)) = self.parts.next() else {
                    return Ok(None);
                };
                let file = match file {
                    Some(file) => Some(file),
                    None => self.open_segment(segment)?,
                };
                self.current =
                    file.map(|file| (BufReader::with_capacity(READ_BUFFER, file), segment.size));
                continue;
            };
            match record::decode(input, *remaining)? {
                Decoded::Record(record, length) => {
                    *remaining -= length;
                    if record.seq >= self.from {
                        return Ok(Some(record));
                    }
                }
                Decoded::End | Decoded::Torn | Decoded::Bad(_) => self.current = None,
            }
        }
    }

    /// Opens a segment by name. A seal since the reader was made renames it, so a miss looks it
    /// up by its leading number; none means retention deleted it.
    fn open_segment(&self, segment: Segment) -> io::Result<Option<Box<dyn File>>> {
        let fs = self.fs.as_ref();
        if let Some(file) = open_if_present(fs, &self.dir.join(segment.name()))? {
            return Ok(Some(file));
        }
        let renamed = fs
            .read_dir(&self.dir)?
            .into_iter()
            .find(|name| Segment::parse(name).is_some_and(|found| found.named == segment.named));
        match renamed {
            Some(name) => open_if_present(fs, &self.dir.join(name)),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests;

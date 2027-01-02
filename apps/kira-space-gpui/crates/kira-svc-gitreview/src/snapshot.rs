//! A reviewed file's stored bytes: raw deflate, capped, its length checked on the way out.

use std::io::{self, Read as _, Write as _};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use kira_wire::gitreview::LineRange;

/// A larger file is recorded without its content.
pub const MAX_SNAPSHOT_BYTES: usize = 1 << 20;

pub fn compress(raw: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(raw)?;
    encoder.finish()
}

/// Inflates at most one byte past `cap`, so a hostile row cannot grow without bound.
fn inflate(compressed: &[u8], cap: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut decoder = DeflateDecoder::new(compressed).take(cap as u64 + 1);
    decoder.read_to_end(&mut out)?;
    Ok(out)
}

fn refused(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// The `length` bytes `compressed` was made of; another length means a damaged row.
pub fn decompress(compressed: &[u8], length: i64) -> io::Result<Vec<u8>> {
    let cap = usize::try_from(length)
        .ok()
        .filter(|length| *length <= MAX_SNAPSHOT_BYTES)
        .ok_or_else(|| refused(format!("stored length {length} is out of range")))?;
    let raw = inflate(compressed, cap)?;
    if raw.len() != cap {
        return Err(refused(format!(
            "decompressed length {} is not the stored length {cap}",
            raw.len()
        )));
    }
    Ok(raw)
}

/// [`decompress`] for a row that stores no length.
pub fn decompress_capped(compressed: &[u8]) -> io::Result<Vec<u8>> {
    let raw = inflate(compressed, MAX_SNAPSHOT_BYTES)?;
    if raw.len() > MAX_SNAPSHOT_BYTES {
        return Err(refused("stored content is over the limit".into()));
    }
    Ok(raw)
}

/// The lines of `range` with their newlines.
pub fn snapshot_lines(content: &[u8], range: &LineRange) -> Vec<u8> {
    let lines = content.split_inclusive(|byte| *byte == b'\n');
    let numbered = (1..).zip(lines);
    let wanted = numbered.take_while(|(line, _)| *line <= range.end);
    wanted
        .filter(|(line, _)| *line >= range.start)
        .flat_map(|(_, bytes)| bytes.iter().copied())
        .collect()
}

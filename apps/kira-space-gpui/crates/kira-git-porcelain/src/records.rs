//! Cutting git output into records and fields.

use bstr::ByteSlice as _;

use crate::{Error, Result, invalid};

/// `%x1f`, only where the hostile field is provably last; other formats use NUL, as names can
/// carry 0x1f.
pub(crate) const FIELD_DELIM: u8 = 0x1f;

/// Bound on unterminated data, so a killed process cannot grow the buffer.
const MAX_REMAINDER: usize = 64 << 20;

/// Splits delimiter-terminated output across arbitrary chunks.
#[derive(Debug)]
pub struct RecordSplitter {
    delim: u8,
    remainder: Vec<u8>,
}

impl RecordSplitter {
    pub fn new(delim: u8) -> Self {
        Self {
            delim,
            remainder: Vec::new(),
        }
    }

    /// Every record completed by `chunk`, ones begun earlier included.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<Vec<u8>>> {
        // The kept bytes hold no delimiter, so the search starts at the new ones.
        let mut from = self.remainder.len();
        self.remainder.extend_from_slice(chunk);
        let mut records = Vec::new();
        let mut start = 0;
        while let Some(found) = self.remainder[from..].find_byte(self.delim) {
            let end = from + found;
            records.push(self.remainder[start..end].to_vec());
            start = end + 1;
            from = start;
        }
        self.remainder.drain(..start);
        if self.remainder.len() > MAX_REMAINDER {
            return Err(Error::RecordTooLarge);
        }
        Ok(records)
    }

    /// The bytes left unterminated, which a process killed mid-write leaves behind.
    pub fn flush(&mut self) -> Option<Vec<u8>> {
        (!self.remainder.is_empty()).then(|| std::mem::take(&mut self.remainder))
    }

    /// Splits a whole output, which must end with a delimiter.
    pub(crate) fn split_all(raw: &[u8], delim: u8, what: &str) -> Result<Vec<Vec<u8>>> {
        let mut splitter = Self::new(delim);
        let records = splitter.push(raw)?;
        match splitter.flush() {
            Some(rest) => Err(invalid!(
                "porcelain: {what}: unterminated trailing bytes: {:?}",
                rest.as_bstr()
            )),
            None => Ok(records),
        }
    }
}

/// Batches a flat NUL-delimited field stream into records of a fixed field count: NUL is the one
/// delimiter safe in a non-last position.
#[derive(Debug)]
pub struct FieldGrouper {
    field_count: usize,
    pending: Vec<Vec<u8>>,
}

impl FieldGrouper {
    pub fn new(field_count: usize) -> Self {
        Self {
            field_count,
            pending: Vec::new(),
        }
    }

    /// Every complete group now available, oldest first.
    pub fn push(&mut self, fields: Vec<Vec<u8>>) -> Vec<Vec<Vec<u8>>> {
        self.pending.extend(fields);
        let complete = self.pending.len() / self.field_count * self.field_count;
        let mut taken = self.pending.drain(..complete);
        (0..complete / self.field_count)
            .map(|_| taken.by_ref().take(self.field_count).collect())
            .collect()
    }

    /// The ungrouped fields; some only on a protocol violation.
    pub fn flush(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.pending)
    }
}

/// `bytes` split on `delim` into `n` fields, the last absorbing the rest; fewer than `n` only for
/// a malformed record.
pub fn split_limited_fields(bytes: &[u8], delim: u8, n: usize) -> Vec<&[u8]> {
    bytes.splitn(n, |&b| b == delim).collect()
}

/// One NUL-fielded record, its trailing NUL included.
pub(crate) fn split_nul_record(raw: &[u8], field_count: usize) -> Result<Vec<&[u8]>> {
    let Some(body) = raw.strip_suffix(b"\0") else {
        return Err(invalid!(
            "porcelain: NUL-fielded record missing its trailing NUL terminator"
        ));
    };
    let fields: Vec<&[u8]> = body.split(|&b| b == 0).collect();
    if fields.len() != field_count {
        return Err(invalid!(
            "porcelain: NUL-fielded record has the wrong field count"
        ));
    }
    Ok(fields)
}

/// `%00`-terminated fields in records of `n`; git's newline between records starts every n-th one.
pub(crate) fn split_nul_records<'a>(
    raw: &'a [u8],
    n: usize,
    what: &str,
) -> Result<Vec<Vec<&'a [u8]>>> {
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let mut parts: Vec<&[u8]> = raw.split(|&b| b == 0).collect();
    let last = parts.pop().unwrap_or_default();
    if last != b"\n" {
        return Err(invalid!(
            "porcelain: {what} stream: unexpected trailing bytes: {:?}",
            last.as_bstr()
        ));
    }
    if !parts.len().is_multiple_of(n) {
        return Err(invalid!(
            "porcelain: {what} stream: {} fields, not a multiple of {n}",
            parts.len()
        ));
    }
    parts
        .chunks(n)
        .enumerate()
        .map(|(i, chunk)| {
            let mut record = chunk.to_vec();
            if i > 0 {
                record[0] = record[0].strip_prefix(b"\n").ok_or_else(|| {
                    invalid!("porcelain: {what} stream: record {i} missing its leading newline")
                })?;
            }
            Ok(record)
        })
        .collect()
}

/// `key value` at the first space; a bare flag has an empty value.
pub(crate) fn cut_first_space(line: &[u8]) -> (&[u8], &[u8]) {
    line.split_once_str(" ").unwrap_or((line, b""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(records: &[Vec<u8>]) -> Vec<&[u8]> {
        records.iter().map(Vec::as_slice).collect()
    }

    #[test]
    fn record_splitter_split_across_three_pushes() -> Result<()> {
        let mut splitter = RecordSplitter::new(0);
        let full = b"recordAAAA\0recordB\0";
        let mut got = Vec::new();
        for chunk in [&full[..3], &full[3..12], &full[12..]] {
            got.extend(splitter.push(chunk)?);
        }
        assert_eq!(strings(&got), [&b"recordAAAA"[..], b"recordB"]);
        assert_eq!(splitter.flush(), None);
        Ok(())
    }

    #[test]
    fn record_splitter_delimiter_as_first_and_last_byte_of_a_chunk() -> Result<()> {
        let mut splitter = RecordSplitter::new(0);
        assert_eq!(strings(&splitter.push(b"\0tail")?), [&b""[..]]);
        assert_eq!(strings(&splitter.push(b"more\0")?), [&b"tailmore"[..]]);
        assert_eq!(splitter.flush(), None);
        Ok(())
    }

    #[test]
    fn record_splitter_no_trailing_empty_record_after_final_nul() -> Result<()> {
        let mut splitter = RecordSplitter::new(0);
        assert_eq!(strings(&splitter.push(b"a\0b\0")?), [&b"a"[..], b"b"]);
        Ok(())
    }

    #[test]
    fn record_splitter_flush_surfaces_a_genuine_partial_record() -> Result<()> {
        let mut splitter = RecordSplitter::new(0);
        splitter.push(b"a\0partial-tail-no-terminator")?;
        assert_eq!(
            splitter.flush().as_deref(),
            Some(&b"partial-tail-no-terminator"[..])
        );
        assert_eq!(splitter.flush(), None);
        Ok(())
    }

    #[test]
    fn record_splitter_remainder_cap() {
        let mut splitter = RecordSplitter::new(0);
        let huge = vec![b'x'; MAX_REMAINDER + 1];
        assert_eq!(splitter.push(&huge), Err(Error::RecordTooLarge));
    }

    #[test]
    fn split_limited_fields_final_field_absorbs_extra_delimiters() {
        assert_eq!(
            split_limited_fields(b"a\x1fb\x1fc\x1fd\x1fe", 0x1f, 3),
            [&b"a"[..], b"b", b"c\x1fd\x1fe"]
        );
    }

    #[test]
    fn split_limited_fields_too_few_delimiters() {
        assert_eq!(split_limited_fields(b"a\x1fb", 0x1f, 5), [&b"a"[..], b"b"]);
    }
}

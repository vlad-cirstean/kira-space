//! One line's `blame --line-porcelain`.

use bstr::ByteSlice as _;
use kira_wire::porcelain::BlameLine;

use crate::path::wire_text;
use crate::records::cut_first_space;
use crate::{Args, Result, args, invalid, path_arg};

/// Git's id for a line in no commit yet.
pub const UNCOMMITTED_BLAME_SHA: &str = "0000000000000000000000000000000000000000";

/// An all-zero id of SHA-1 or SHA-256 width.
pub fn is_uncommitted_blame_sha(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b == b'0')
}

/// The caller checks that `rev` is no flag.
pub fn blame_line_args(rev: Option<&str>, path: &[u8], line: u32) -> Args {
    let mut out = args(["blame", "--line-porcelain", "-L"]);
    out.push(format!("{line},{line}").into());
    out.extend(rev.map(Into::into));
    out.extend(["--".into(), path_arg(path)]);
    out
}

/// One hunk; unknown attributes are skipped.
pub fn parse_blame_line(raw: &[u8]) -> Result<BlameLine> {
    let mut lines = raw
        .strip_suffix(b"\n")
        .unwrap_or(raw)
        .split(|&b| b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line));
    if raw.is_empty() {
        return Err(invalid!("porcelain: blame: empty output"));
    }
    let header = lines.next().unwrap_or_default();
    let (sha, _) = cut_first_space(header);
    if sha.is_empty() || sha.len() == header.len() {
        return Err(invalid!(
            "porcelain: blame: malformed commit-info line {:?}",
            header.as_bstr()
        ));
    }
    let mut out = BlameLine {
        sha: wire_text(sha),
        ..BlameLine::default()
    };
    for line in lines {
        // The tab-prefixed content line ends the hunk.
        if line.first() == Some(&b'\t') {
            return Ok(out);
        }
        let (key, value) = cut_first_space(line);
        match key {
            b"author" => out.author = wire_text(value),
            b"author-time" => {
                let value = wire_text(value);
                out.author_time_seconds = value
                    .parse()
                    .map_err(|e| invalid!("porcelain: blame: bad author-time {value:?}: {e}"))?;
            }
            b"summary" => out.summary = wire_text(value),
            _ => {}
        }
    }
    Err(invalid!(
        "porcelain: blame: no content line found in {:?}",
        raw.as_bstr()
    ))
}

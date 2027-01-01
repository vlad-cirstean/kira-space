//! `git show` of one commit: signature, trailers and body.

use std::sync::LazyLock;

use kira_wire::porcelain::{CommitSignature, CommitTrailer};
use regex::Regex;

use crate::log::LOG_FORMAT;
use crate::path::wire_text;
use crate::records::split_nul_record;
use crate::{Args, Result, args};

/// In the walk's format, so that `parse_log_record_from_raw` reads it.
pub fn show_metadata_args(sha: &str) -> Args {
    let mut out = args(["show", "-s", "--decorate=full", "-z"]);
    out.extend([
        format!("--format={LOG_FORMAT}").into(),
        sha.into(),
        "--".into(),
    ]);
    out
}

const FIELD_COUNT: usize = 4;

/// Trailers and signer are attacker text and can carry 0x1f, so NUL delimits.
const BODY_AND_SIGNATURE_FORMAT: &str = "%G?%x00%GS%x00%(trailers:only=true,unfold=true)%x00%b";

pub fn show_body_and_signature_args(sha: &str) -> Args {
    let mut out = args(["show", "-s", "-z"]);
    out.extend([
        format!("--format={BODY_AND_SIGNATURE_FORMAT}").into(),
        sha.into(),
        "--".into(),
    ]);
    out
}

/// `%(trailers:only=true,unfold=true)`; a line without `": "` stays, with no value.
pub fn parse_trailer_block(raw: &str) -> Vec<CommitTrailer> {
    raw.split('\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (token, value) = line.split_once(": ").unwrap_or((line, ""));
            CommitTrailer {
                token: token.to_owned(),
                value: value.to_owned(),
            }
        })
        .collect()
}

fn is_trailer_line(line: &str) -> bool {
    static TRAILER: LazyLock<Regex> = LazyLock::new(|| {
        #[expect(clippy::expect_used, reason = "a literal pattern")]
        Regex::new(r"^[A-Za-z][A-Za-z0-9-]*:").expect("pattern")
    });
    // The second half is a folded continuation.
    TRAILER.is_match(line) || line.starts_with(char::is_whitespace)
}

fn without_blank_tail<'a, 'b>(mut lines: &'b [&'a str]) -> &'b [&'a str] {
    while let [rest @ .., last] = lines
        && last.trim().is_empty()
    {
        lines = rest;
    }
    lines
}

/// `%b` without its last paragraph, if every line of it is a trailer.
pub fn split_trailer_block(body: &str, trailers: &[CommitTrailer]) -> String {
    if trailers.is_empty() {
        return body.to_owned();
    }
    let all: Vec<&str> = body.split('\n').collect();
    let lines = without_blank_tail(&all);
    let start = lines
        .iter()
        .rposition(|line| line.trim().is_empty())
        .map_or(0, |at| at + 1);
    if lines.is_empty() || !lines[start..].iter().all(|line| is_trailer_line(line)) {
        return body.to_owned();
    }
    without_blank_tail(&lines[..start]).join("\n")
}

/// The signature, the trailers and the body without them.
pub fn parse_show_body_and_signature(
    raw: &[u8],
) -> Result<(CommitSignature, Vec<CommitTrailer>, String)> {
    let fields = split_nul_record(raw, FIELD_COUNT)?;
    let signature = CommitSignature {
        status: wire_text(fields[0]),
        signer: wire_text(fields[1]),
    };
    let trailers = parse_trailer_block(&wire_text(fields[2]));
    let body = split_trailer_block(&wire_text(fields[3]), &trailers);
    Ok((signature, trailers, body))
}

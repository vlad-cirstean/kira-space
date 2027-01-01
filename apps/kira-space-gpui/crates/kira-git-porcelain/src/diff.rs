//! One file's unified patch.

use std::sync::LazyLock;

use bstr::ByteSlice as _;
use kira_wire::porcelain::{DiffHunk, DiffLine, DiffLineKind};
use regex::Regex;
use regex::bytes::Regex as BytesRegex;

use crate::path::wire_text;
use crate::{Args, Result, args, invalid, path_arg};

/// One file's patch against a parent; `original` renders a rename, no `from` diffs a root commit.
pub fn file_diff_args(from: Option<&str>, to: &str, path: &[u8], original: Option<&[u8]>) -> Args {
    let mut out = args([
        "diff-tree",
        "-r",
        "-p",
        "-M",
        "-C",
        "--no-commit-id",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "-z",
        "--unified=3",
    ]);
    crate::diff_tree::push_rev_pair(&mut out, from, to);
    out.push("--".into());
    out.extend(original.map(path_arg));
    out.push(path_arg(path));
    out
}

/// `rev`'s path against the working tree. No `--no-optional-locks`: it exits 129 there.
pub fn worktree_diff_args(rev: &str, path: &[u8]) -> Args {
    let mut out = args([
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=all",
        "--no-renames",
        "-z",
        "--unified=3",
    ]);
    out.extend([rev.into(), "--".into(), path_arg(path)]);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyReason {
    ModeChangeOnly,
    /// A pure rename or copy, or a header with no content.
    Identical,
}

impl EmptyReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ModeChangeOnly => "modeChangeOnly",
            Self::Identical => "identical",
        }
    }
}

/// Narrower than the wire's body: the session decides `tooLarge` and reads binary sizes.
#[derive(Clone, Debug, PartialEq)]
pub enum ParsedBody {
    Text(Vec<DiffHunk>),
    /// Object ids from the `index <old>..<new>` line.
    Binary {
        old_oid: String,
        new_oid: String,
    },
    /// A whole-content add or delete of an LFS pointer.
    LfsPointer {
        /// Verbatim after `oid `.
        oid: String,
        bytes: i64,
    },
    Empty(EmptyReason),
}

fn pattern(source: &str) -> BytesRegex {
    #[expect(clippy::expect_used, reason = "a literal pattern")]
    BytesRegex::new(source).expect("pattern")
}

static INDEX_LINE: LazyLock<BytesRegex> =
    LazyLock::new(|| pattern(r"(?-u)^index ([0-9a-f]+)\.\.([0-9a-f]+)(?: \d+)?$"));
static HUNK_HEADER: LazyLock<BytesRegex> =
    LazyLock::new(|| pattern(r"(?-u)^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@ ?(.*)$"));
static LFS_POINTER: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "a literal pattern")]
    Regex::new(
        r"^version https://git-lfs\.github\.com/spec/v1\noid (sha256:[0-9a-f]{64})\nsize ([0-9]+)(?:\n|$)",
    )
    .expect("pattern")
});

/// [`file_diff_args`]' output. A hunk that disagrees with its header's counts is an error.
pub fn parse_file_diff_body(raw: &[u8]) -> Result<ParsedBody> {
    if raw.is_empty() {
        return Ok(ParsedBody::Empty(EmptyReason::Identical));
    }
    let lines: Vec<&[u8]> = raw
        .strip_suffix(b"\n")
        .unwrap_or(raw)
        .split(|&b| b == b'\n')
        .collect();
    let mut oids = None;
    let (mut old_mode, mut new_mode) = (false, false);
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with(b"Binary files ") && line.ends_with(b" differ") {
            let (old_oid, new_oid) =
                oids.ok_or_else(|| invalid!("porcelain: binary diff with no index line"))?;
            return Ok(ParsedBody::Binary { old_oid, new_oid });
        } else if line.starts_with(b"@@ ") {
            return Ok(lfs_or_text(parse_hunks(&lines[i..])?));
        } else if line.starts_with(b"index ") {
            let found = INDEX_LINE.captures(line).ok_or_else(|| {
                invalid!("porcelain: unrecognised index line {:?}", line.as_bstr())
            })?;
            oids = Some((wire_text(&found[1]), wire_text(&found[2])));
        } else if line.starts_with(b"old mode ") {
            old_mode = true;
        } else if line.starts_with(b"new mode ") {
            new_mode = true;
        }
    }
    Ok(ParsedBody::Empty(if old_mode && new_mode {
        EmptyReason::ModeChangeOnly
    } else {
        EmptyReason::Identical
    }))
}

/// A single hunk of only additions or only deletions that matches the pointer spec.
fn lfs_or_text(hunks: Vec<DiffHunk>) -> ParsedBody {
    lfs_pointer(&hunks).unwrap_or(ParsedBody::Text(hunks))
}

fn lfs_pointer(hunks: &[DiffHunk]) -> Option<ParsedBody> {
    let [hunk] = hunks else { return None };
    if hunk.lines.iter().any(|l| l.kind == DiffLineKind::CONTEXT) {
        return None;
    }
    let added = hunk.lines.iter().filter(|l| l.kind == DiffLineKind::ADD);
    let mut text = String::new();
    let mut last = None;
    for line in added {
        text.push_str(&line.text);
        text.push('\n');
        last = Some(line);
    }
    if last?.no_newline_at_eof {
        text.pop();
    }
    let found = LFS_POINTER.captures(&text)?;
    Some(ParsedBody::LfsPointer {
        oid: found[1].to_owned(),
        bytes: found[2].parse().ok()?,
    })
}

fn parse_hunks(lines: &[&[u8]]) -> Result<Vec<DiffHunk>> {
    let mut hunks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let header = HUNK_HEADER.captures(lines[i]).ok_or_else(|| {
            invalid!(
                "porcelain: expected a hunk header, got {:?}",
                lines[i].as_bstr()
            )
        })?;
        let number = |group: usize| -> Result<Option<i64>> {
            let Some(found) = header.get(group) else {
                return Ok(None);
            };
            let text = wire_text(found.as_bytes());
            text.parse()
                .map(Some)
                .map_err(|e| invalid!("porcelain: hunk header number {text:?}: {e}"))
        };
        let (hunk, consumed) = parse_one_hunk(
            DiffHunk {
                old_start: number(1)?.unwrap_or(0),
                old_lines: number(2)?.unwrap_or(1),
                new_start: number(3)?.unwrap_or(0),
                new_lines: number(4)?.unwrap_or(1),
                heading: wire_text(header.get(5).map_or(&b""[..], |m| m.as_bytes())),
                lines: Vec::new(),
            },
            &lines[i + 1..],
        )?;
        hunks.push(hunk);
        i += 1 + consumed;
    }
    Ok(hunks)
}

/// Exactly the header's content lines. A `\ No newline` marker belongs to the line before it.
fn parse_one_hunk(mut hunk: DiffHunk, rest: &[&[u8]]) -> Result<(DiffHunk, usize)> {
    let (mut old_seen, mut new_seen) = (0, 0);
    let mut consumed = 0;
    while let Some(&line) = rest.get(consumed) {
        // Checked before the counts: the marker can trail the last line.
        if line.first() == Some(&b'\\') {
            let previous = hunk.lines.last_mut().ok_or_else(|| {
                invalid!("porcelain: {:?} with no preceding line", line.as_bstr())
            })?;
            previous.no_newline_at_eof = true;
            consumed += 1;
            continue;
        }
        if old_seen >= hunk.old_lines && new_seen >= hunk.new_lines {
            break;
        }
        // `diff.suppressBlankEmpty` prints a bare line for blank context.
        let (marker, text) = match line.split_first() {
            Some((&marker, text)) => (marker, text),
            None => (b' ', line),
        };
        let (kind, old, new) = match marker {
            b' ' => (DiffLineKind::CONTEXT, true, true),
            b'-' => (DiffLineKind::DEL, true, false),
            b'+' => (DiffLineKind::ADD, false, true),
            other => {
                return Err(invalid!(
                    "porcelain: unrecognised hunk line marker {:?} in {:?}",
                    char::from(other),
                    line.as_bstr()
                ));
            }
        };
        hunk.lines.push(DiffLine {
            kind,
            text: wire_text(text),
            old_line: old.then(|| hunk.old_start + old_seen),
            new_line: new.then(|| hunk.new_start + new_seen),
            no_newline_at_eof: false,
        });
        old_seen += i64::from(old);
        new_seen += i64::from(new);
        consumed += 1;
    }
    if old_seen != hunk.old_lines || new_seen != hunk.new_lines {
        return Err(invalid!(
            "porcelain: hunk @@ -{},{} +{},{} @@ counts disagreed with its content (saw -{old_seen} +{new_seen})",
            hunk.old_start,
            hunk.old_lines,
            hunk.new_start,
            hunk.new_lines
        ));
    }
    Ok((hunk, consumed))
}

/// Whether the header, before the first hunk, shows a deletion on disk.
pub fn has_deleted_post_image(raw: &[u8]) -> bool {
    raw.split(|&b| b == b'\n')
        .take_while(|line| !line.starts_with(b"@@ "))
        .any(|line| line.starts_with(b"deleted file mode") || line == b"+++ /dev/null")
}

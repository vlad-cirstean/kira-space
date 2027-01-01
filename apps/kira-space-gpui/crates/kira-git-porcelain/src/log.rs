//! `git log`: the walk's arguments and the commit record.

use std::ffi::OsString;

use kira_wire::porcelain::{CommitIdentity, DecorationRef, DecorationRefKind};

use crate::path::wire_text;
use crate::records::split_nul_record;
use crate::{Args, Result, args, invalid};

/// NUL-separated: git keeps a literal 0x1f in hostile names. A reorder changes [`FIELD_COUNT`] and
/// [`parse_log_record`].
pub const LOG_FORMAT: &str = "%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%D%x00%s";
pub const FIELD_COUNT: usize = 10;

/// [`LOG_FORMAT`] plus the raw body.
pub const SCAN_FORMAT: &str =
    "%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%D%x00%s%x00%b";
pub const SCAN_FIELD_COUNT: usize = 11;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommitRecord {
    pub sha: String,
    /// In `%P`'s own order.
    pub parents: Vec<String>,
    pub author: CommitIdentity,
    pub committer: CommitIdentity,
    pub decoration: Vec<DecorationRef>,
    pub subject: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScanRecord {
    pub sha: String,
    pub subject: String,
    pub body: String,
    pub author: CommitIdentity,
    pub committer: CommitIdentity,
}

/// A `<base>..<branch>` range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeSpec {
    pub base: String,
    pub branch: String,
}

impl RangeSpec {
    /// Two dots, so that no caller drifts to three.
    pub fn token(&self) -> String {
        format!("{}..{}", self.base, self.branch)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Head,
}

/// One walk's rev set, shared by the walk, the count and the tail scan so all see the same commits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkSpec {
    pub scope: Scope,
    /// Walks the range instead of the scope's rev set.
    pub range: Option<RangeSpec>,
    pub stash_shas: Vec<String>,
    pub include_stash: bool,
    /// Keeps `refs/stash` out of `--all`.
    pub exclude_stash: bool,
}

/// `--date-order` puts children first, `-z` ends each record with NUL.
fn log_base_args(format: &str) -> Args {
    let mut out = args([
        "log",
        "--decorate=full",
        "--decorate-refs-exclude=refs/remotes/*/HEAD",
        "--date-order",
        "-z",
    ]);
    out.push(format!("--format={format}").into());
    out
}

/// `--all` leaves out `refs/kira/*` and, when set, `refs/stash`.
pub fn rev_set_args(spec: &WalkSpec) -> Args {
    let mut out: Args = match (&spec.range, spec.scope) {
        (Some(range), _) => vec![range.token().into()],
        (None, Scope::Head) => args(["HEAD"]),
        (None, Scope::All) => {
            let mut all = args(["--exclude=refs/kira/*"]);
            if spec.exclude_stash {
                all.push("--exclude=refs/stash".into());
            }
            all.push("--all".into());
            all
        }
    };
    if spec.include_stash {
        out.extend(spec.stash_shas.iter().map(OsString::from));
    }
    out
}

/// [`rev_set_args`] plus `--`: without it a file named like a rev makes git fail as ambiguous.
pub fn walk_args(spec: &WalkSpec) -> Args {
    let mut out = rev_set_args(spec);
    out.push("--".into());
    out
}

fn log_args(format: &str, spec: &WalkSpec) -> Args {
    let mut out = log_base_args(format);
    out.extend(walk_args(spec));
    out
}

pub fn log_session_args(spec: &WalkSpec) -> Args {
    log_args(LOG_FORMAT, spec)
}

/// [`log_session_args`] from row `skip` on, for a walk whose process ended.
pub fn log_session_skip_args(spec: &WalkSpec, skip: usize) -> Args {
    let mut out = log_base_args(LOG_FORMAT);
    out.push(format!("--skip={skip}").into());
    out.extend(walk_args(spec));
    out
}

/// Differs from [`log_session_args`] in the format only, so loaded rows prefix the scan.
pub fn log_scan_args(spec: &WalkSpec) -> Args {
    log_args(SCAN_FORMAT, spec)
}

fn unix_seconds(field: &[u8], what: &str) -> Result<i64> {
    std::str::from_utf8(field)
        .ok()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| invalid!("porcelain: {what}: invalid seconds {:?}", wire_text(field)))
}

fn identities<F: AsRef<[u8]>>(fields: &[F]) -> Result<(CommitIdentity, CommitIdentity)> {
    let identity = |at: usize, what: &str| -> Result<CommitIdentity> {
        Ok(CommitIdentity {
            name: wire_text(fields[at].as_ref()),
            email: wire_text(fields[at + 1].as_ref()),
            timestamp: unix_seconds(fields[at + 2].as_ref(), what)?,
        })
    };
    Ok((identity(2, "author time")?, identity(5, "committer time")?))
}

pub(crate) fn parents(field: &[u8]) -> Vec<String> {
    wire_text(field)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// One [`LOG_FORMAT`] record already split into fields.
pub fn parse_log_record<F: AsRef<[u8]>>(fields: &[F]) -> Result<CommitRecord> {
    if fields.len() != FIELD_COUNT {
        return Err(invalid!(
            "porcelain: log record has {} fields, want {FIELD_COUNT}",
            fields.len()
        ));
    }
    let (author, committer) = identities(fields)?;
    Ok(CommitRecord {
        sha: wire_text(fields[0].as_ref()),
        parents: parents(fields[1].as_ref()),
        author,
        committer,
        decoration: decoration(&wire_text(fields[8].as_ref())),
        subject: wire_text(fields[9].as_ref()),
    })
}

/// One [`LOG_FORMAT`] record with its trailing NUL.
pub fn parse_log_record_from_raw(raw: &[u8]) -> Result<CommitRecord> {
    parse_log_record(&split_nul_record(raw, FIELD_COUNT)?)
}

/// One [`SCAN_FORMAT`] record; `%P` and `%D` are dropped.
pub fn parse_scan_record<F: AsRef<[u8]>>(fields: &[F]) -> Result<ScanRecord> {
    if fields.len() != SCAN_FIELD_COUNT {
        return Err(invalid!(
            "porcelain: scan record has {} fields, want {SCAN_FIELD_COUNT}",
            fields.len()
        ));
    }
    let (author, committer) = identities(fields)?;
    // Git ends the body with one newline of its own; the body's blank lines stay.
    let body = fields[10].as_ref();
    let body = body.strip_suffix(b"\n").unwrap_or(body);
    Ok(ScanRecord {
        sha: wire_text(fields[0].as_ref()),
        subject: wire_text(fields[9].as_ref()),
        body: wire_text(body),
        author,
        committer,
    })
}

fn decoration(raw: &str) -> Vec<DecorationRef> {
    if raw.is_empty() {
        return Vec::new();
    }
    raw.split(", ").filter_map(decoration_token).collect()
}

/// A `%D` token by its full-ref prefix; an unknown bare word is ignored.
fn decoration_token(token: &str) -> Option<DecorationRef> {
    let of = |kind: DecorationRefKind, name: &str| DecorationRef {
        kind,
        name: name.to_owned(),
        ..DecorationRef::default()
    };
    if token == "HEAD" {
        return Some(of(DecorationRefKind::HEAD, ""));
    }
    if let Some(name) = token.strip_prefix("HEAD -> ") {
        let name = name.strip_prefix("refs/heads/").unwrap_or(name);
        return Some(DecorationRef {
            is_head: true,
            ..of(DecorationRefKind::BRANCH, name)
        });
    }
    if let Some(name) = token.strip_prefix("tag: ") {
        let name = name.strip_prefix("refs/tags/").unwrap_or(name);
        return Some(of(DecorationRefKind::TAG, name));
    }
    // Only `refs/stash` itself decorates a commit, so the index is 0.
    if token == "refs/stash" {
        return Some(of(DecorationRefKind::STASH, ""));
    }
    [
        ("refs/heads/", DecorationRefKind::BRANCH),
        ("refs/remotes/", DecorationRefKind::REMOTE_BRANCH),
        ("refs/tags/", DecorationRefKind::TAG),
    ]
    .into_iter()
    .find_map(|(prefix, kind)| token.strip_prefix(prefix).map(|name| of(kind, name)))
    .or_else(|| {
        token
            .starts_with("refs/")
            .then(|| of(DecorationRefKind::BRANCH, token))
    })
}

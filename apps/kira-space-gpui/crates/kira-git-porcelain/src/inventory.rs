//! Branch inventory and the passive reconcile's snapshot.

use bstr::BString;

use crate::path::{nfc, wire_text};
use crate::records::split_nul_records;
use crate::refs::{Track, parse_track};
use crate::{Args, Result, args};

/// `authoremail:trim` so that it compares with `git config user.email`.
pub const INVENTORY_FORMAT: &str = "%(refname)%00%(objectname)%00%(committerdate:unix)%00\
     %(authorname)%00%(authoremail:trim)%00%(worktreepath)%00%(upstream)%00%(upstream:track)%00";
const INVENTORY_FIELD_COUNT: usize = 8;

/// Without committer date or track, which walk history per tracked branch.
pub const SNAPSHOT_FORMAT: &str = "%(refname)%00%(objectname)%00%(worktreepath)%00%(upstream)%00";
const SNAPSHOT_FIELD_COUNT: usize = 4;

pub(crate) fn branches(format: &str, sort: Option<&str>) -> Args {
    let mut out = args(["for-each-ref"]);
    out.push(format!("--format={format}").into());
    out.extend(sort.map(Into::into));
    out.extend(args([
        "--exclude=refs/remotes/*/HEAD",
        "refs/heads",
        "refs/remotes",
    ]));
    out
}

/// Local and remote-tracking branches, newest first.
pub fn inventory_args() -> Args {
    branches(INVENTORY_FORMAT, Some("--sort=-committerdate"))
}

pub fn snapshot_args() -> Args {
    branches(SNAPSHOT_FORMAT, None)
}

/// A snapshot row fills `refname`, `short`, `remote`, `tip`, `worktree_path` and `upstream` only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InventoryRef {
    pub refname: String,
    pub short: String,
    pub tip: String,
    pub remote: String,
    pub committer_unix: i64,
    pub author_name: String,
    pub author_email: String,
    pub worktree_path: BString,
    pub upstream: String,
    pub upstream_ahead: i64,
    pub upstream_behind: i64,
    pub upstream_gone: bool,
}

/// The short name and the remote: local and remote-only branches share one short-name space.
pub(crate) fn split_ref(refname: &str) -> (&str, &str) {
    if let Some(name) = refname.strip_prefix("refs/heads/") {
        (name, "")
    } else if let Some(rest) = refname.strip_prefix("refs/remotes/") {
        rest.split_once('/')
            .map_or((rest, ""), |(remote, short)| (short, remote))
    } else {
        (refname, "")
    }
}

fn named(refname: &[u8]) -> InventoryRef {
    let refname = wire_text(refname);
    let (short, remote) = split_ref(&refname);
    InventoryRef {
        short: short.to_owned(),
        remote: remote.to_owned(),
        refname,
        ..InventoryRef::default()
    }
}

pub fn parse_inventory(raw: &[u8]) -> Result<Vec<InventoryRef>> {
    Ok(split_nul_records(raw, INVENTORY_FIELD_COUNT, "inventory")?
        .iter()
        .map(|f| {
            let mut row = InventoryRef {
                tip: wire_text(f[1]),
                committer_unix: wire_text(f[2]).parse().unwrap_or(0),
                author_name: wire_text(f[3]),
                author_email: wire_text(f[4]),
                worktree_path: nfc(f[5]),
                upstream: wire_text(f[6]),
                ..named(f[0])
            };
            match parse_track(&wire_text(f[7])) {
                Track::None => {}
                Track::Gone => row.upstream_gone = true,
                Track::Counts { ahead, behind } => {
                    (row.upstream_ahead, row.upstream_behind) = (ahead, behind);
                }
            }
            row
        })
        .collect())
}

pub fn parse_snapshot(raw: &[u8]) -> Result<Vec<InventoryRef>> {
    Ok(split_nul_records(raw, SNAPSHOT_FIELD_COUNT, "snapshot")?
        .iter()
        .map(|f| InventoryRef {
            tip: wire_text(f[1]),
            worktree_path: nfc(f[2]),
            upstream: wire_text(f[3]),
            ..named(f[0])
        })
        .collect())
}

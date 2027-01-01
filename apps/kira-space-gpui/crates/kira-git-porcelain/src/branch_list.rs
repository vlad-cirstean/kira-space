//! The lean branch rows of pick-a-branch lists.

use bstr::BString;

use crate::inventory::split_ref;
use crate::path::{nfc, wire_text};
use crate::records::split_nul_records;
use crate::{Args, Result, args};

/// No ahead and behind counts: git walks history once per tracking branch for them.
pub const BRANCH_LIST_FORMAT: &str = "%(refname)%00%(committerdate:unix)%00%(authorname)%00\
     %(authoremail:trim)%00%(upstream:short)%00%(worktreepath)%00%(HEAD)%00%(contents:subject)%00";
const FIELD_COUNT: usize = 8;

/// Local and remote-tracking branches, newest first.
pub fn branch_list_args() -> Args {
    let mut out = args(["for-each-ref"]);
    out.push(format!("--format={BRANCH_LIST_FORMAT}").into());
    out.extend(args([
        "--sort=-committerdate",
        "--exclude=refs/remotes/*/HEAD",
        "refs/heads",
        "refs/remotes",
    ]));
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchListRow {
    pub refname: String,
    pub short: String,
    pub remote: String,
    pub committer_unix: i64,
    pub author_name: String,
    pub author_email: String,
    pub upstream: String,
    pub worktree_path: BString,
    pub subject: String,
    pub is_head: bool,
}

pub fn parse_branch_list(raw: &[u8]) -> Result<Vec<BranchListRow>> {
    Ok(split_nul_records(raw, FIELD_COUNT, "branch list")?
        .iter()
        .map(|f| {
            let refname = wire_text(f[0]);
            let (short, remote) = split_ref(&refname);
            BranchListRow {
                short: short.to_owned(),
                remote: remote.to_owned(),
                committer_unix: wire_text(f[1]).parse().unwrap_or(0),
                author_name: wire_text(f[2]),
                author_email: wire_text(f[3]),
                upstream: wire_text(f[4]),
                worktree_path: nfc(f[5]),
                is_head: f[6] == b"*",
                subject: wire_text(f[7]),
                refname,
            }
        })
        .collect())
}

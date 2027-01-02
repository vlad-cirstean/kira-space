//! `git push --porcelain`.

use kira_wire::gitops::RefUpdate;

use crate::path::wire_text;
use crate::{Args, args};

pub fn push_porcelain_args(remote: &str, refspec: &str) -> Args {
    let mut out = args(["push", "--porcelain"]);
    out.extend([remote.into(), refspec.into()]);
    out
}

/// Both sides are named, for an upstream with another name.
fn branch_refspec(local: &str, remote: &str) -> String {
    format!("refs/heads/{local}:refs/heads/{remote}")
}

pub fn push_args(remote: &str, local: &str, remote_branch: &str, set_upstream: bool) -> Args {
    let mut out = args(["push", "--porcelain", "--progress"]);
    if set_upstream {
        out.push("--set-upstream".into());
    }
    out.extend([remote.into(), branch_refspec(local, remote_branch).into()]);
    out
}

/// `plain` is `--force`; otherwise the caller has compared the remote tip it expects.
pub fn force_push_args(remote: &str, local: &str, remote_branch: &str, plain: bool) -> Args {
    let mut out = args(["push", "--porcelain", "--progress"]);
    match plain {
        true => out.push("--force".into()),
        false => out.extend(["--force-with-lease".into(), "--force-if-includes".into()]),
    }
    out.extend([remote.into(), branch_refspec(local, remote_branch).into()]);
    out
}

/// The full ref, so a tag of the same name stays.
pub fn delete_remote_branch_args(remote: &str, branch: &str) -> Args {
    let mut out = args(["push", "--porcelain", "--progress"]);
    out.extend([
        remote.into(),
        "--delete".into(),
        format!("refs/heads/{branch}").into(),
    ]);
    out
}

/// One ref line: `<flag>\t<src>:<dst>\t<summary>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushStatus {
    /// `' '` fast forward, `+` forced, `*` new, `-` deleted, `!` rejected, `=` up to date.
    pub flag: u8,
    pub src: String,
    pub dst: String,
    pub summary: String,
    /// The text in the parentheses that end the summary.
    pub reason: String,
}

/// Other lines, such as the note of `--set-upstream`, are no ref outcome. Empty output is what a
/// delete of a missing ref gives.
pub fn parse_push_porcelain(raw: &[u8]) -> Vec<PushStatus> {
    raw.split(|&b| b == b'\n')
        .filter_map(|line| {
            let line = wire_text(line.strip_suffix(b"\r").unwrap_or(line));
            let mut fields = line.split('\t');
            let (flag, refspec, summary) = (fields.next()?, fields.next()?, fields.next()?);
            let &[flag] = flag.as_bytes() else {
                return None;
            };
            if fields.next().is_some() {
                return None;
            }
            let (src, dst) = refspec.split_once(':')?;
            let reason = summary
                .strip_suffix(')')
                .and_then(|body| body.rsplit_once('('))
                .map_or("", |(_, reason)| reason);
            Some(PushStatus {
                flag,
                src: src.to_owned(),
                dst: dst.to_owned(),
                summary: summary.to_owned(),
                reason: reason.to_owned(),
            })
        })
        .collect()
}

/// `a..b`, or `a...b (forced update)`.
fn from_to(summary: &str) -> Option<(String, String)> {
    let body = summary.split_once(" (").map_or(summary, |(body, _)| body);
    let separator = if body.contains("...") { "..." } else { ".." };
    let (from, to) = body.split_once(separator)?;
    Some((from.to_owned(), to.to_owned()))
}

/// The refs the push moved; rejected and up to date lines moved nothing.
pub fn push_updates(statuses: &[PushStatus]) -> Vec<RefUpdate> {
    statuses
        .iter()
        .filter_map(|status| {
            let (from, to) = match status.flag {
                b' ' | b'+' => {
                    let (from, to) = from_to(&status.summary)?;
                    (Some(from), Some(to))
                }
                b'*' | b'-' => (None, None),
                _ => return None,
            };
            Some(RefUpdate {
                r#ref: status.dst.clone(),
                from,
                to,
                forced: status.flag == b'+',
            })
        })
        .collect()
}

/// The third column of the ref line: `a1b2c3d..e4f5a6b`, `[new branch]` or `[up to date]`.
pub fn push_summary(raw: &[u8]) -> Option<String> {
    raw.split(|&b| b == b'\n')
        .find_map(|line| line.split(|&b| b == b'\t').nth(2))
        .map(|column| wire_text(column).trim().to_owned())
}

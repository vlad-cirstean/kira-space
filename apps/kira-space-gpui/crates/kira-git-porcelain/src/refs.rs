//! `for-each-ref` rows of branches and tags.

use std::sync::LazyLock;

use kira_wire::porcelain::{RefRow, TagAnnotation};
use regex::Regex;
use serde_json::json;

use crate::path::{nfc, wire_text};
use crate::records::split_nul_records;
use crate::{Args, Result, args};

/// NUL-delimited: `%(taggername)` can carry 0x1f.
macro_rules! refs_format {
    () => {
        "%(refname)%00%(objectname)%00%(objecttype)%00%(upstream)%00%(upstream:track)%00\
         %(committerdate:unix)%00%(HEAD)%00%(*objectname)%00%(worktreepath)%00%(taggername)%00\
         %(taggerdate:unix)%00"
    };
}
pub const REFS_FORMAT: &str = refs_format!();
const REFS_FIELD_COUNT: usize = 11;

/// Git still appends a newline after the last `%00`.
pub const TAG_REFS_FORMAT: &str =
    concat!(refs_format!(), "%(contents:subject)%00%(contents:body)%00");
const TAG_REFS_FIELD_COUNT: usize = 13;

/// Branches by committer date; `refs/remotes/<remote>/HEAD` would be a phantom row.
pub fn heads_refs_args() -> Args {
    let mut out = args(["for-each-ref"]);
    out.push(format!("--format={REFS_FORMAT}").into());
    out.extend(args([
        "--sort=-committerdate",
        "--exclude=refs/remotes/*/HEAD",
        "refs/heads",
        "refs/remotes",
    ]));
    out
}

/// Tags in git's version order (v10 after v9).
pub fn tag_refs_args() -> Args {
    let mut out = args(["for-each-ref"]);
    out.push(format!("--format={TAG_REFS_FORMAT}").into());
    out.extend(args(["--sort=-v:refname", "refs/tags"]));
    out
}

/// `%(upstream:track)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Track {
    #[default]
    None,
    Gone,
    Counts {
        ahead: i64,
        behind: i64,
    },
}

pub(crate) fn parse_track(raw: &str) -> Track {
    static AHEAD: LazyLock<Regex> = LazyLock::new(|| count_pattern(r"ahead ([0-9]+)"));
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| count_pattern(r"behind ([0-9]+)"));
    let count = |pattern: &Regex| {
        pattern
            .captures(raw)
            .and_then(|found| found[1].parse().ok())
            .unwrap_or(0)
    };
    match raw {
        "" => Track::None,
        "[gone]" => Track::Gone,
        _ => Track::Counts {
            ahead: count(&AHEAD),
            behind: count(&BEHIND),
        },
    }
}

fn count_pattern(source: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "a literal pattern")]
    Regex::new(source).expect("pattern")
}

fn classify(refname: &str) -> (&'static str, &str) {
    if let Some(name) = refname.strip_prefix("refs/heads/") {
        ("branch", name)
    } else if let Some(name) = refname.strip_prefix("refs/remotes/") {
        ("remoteBranch", name)
    } else {
        ("tag", refname.strip_prefix("refs/tags/").unwrap_or(refname))
    }
}

fn non_empty(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

fn number(field: &[u8]) -> i64 {
    wire_text(field).parse().unwrap_or(0)
}

fn row(fields: &[&[u8]], with_subject: bool) -> RefRow {
    let refname = wire_text(fields[0]);
    let (kind, short_name) = classify(&refname);
    let (kind, short_name) = (kind.to_owned(), short_name.to_owned());
    let tagger = wire_text(fields[9]);
    // A lightweight tag's subject is the commit's, so only an annotated tag has one.
    let annotation = (fields[2] == b"tag" && !tagger.is_empty()).then(|| TagAnnotation {
        tagger,
        date: number(fields[10]),
        subject: if with_subject {
            wire_text(fields[11])
        } else {
            String::new()
        },
        body: if with_subject {
            wire_text(fields[12])
        } else {
            String::new()
        },
    });
    RefRow {
        kind,
        short_name,
        object_id: wire_text(fields[1]),
        peeled_object_id: non_empty(wire_text(fields[7])),
        upstream: non_empty(wire_text(fields[3])),
        track: match parse_track(&wire_text(fields[4])) {
            Track::None => serde_json::Value::Null,
            Track::Gone => json!("gone"),
            Track::Counts { ahead, behind } => json!({ "ahead": ahead, "behind": behind }),
        },
        committer_date: number(fields[5]),
        is_head: fields[6] == b"*",
        // An absolute directory, composed as the repository's root is.
        checked_out_in: non_empty(wire_text(&nfc(fields[8]))),
        annotation,
        refname,
    }
}

/// [`heads_refs_args`]' output, or [`tag_refs_args`]' with `with_subject`.
pub fn parse_ref_rows(raw: &[u8], with_subject: bool) -> Result<Vec<RefRow>> {
    let count = if with_subject {
        TAG_REFS_FIELD_COUNT
    } else {
        REFS_FIELD_COUNT
    };
    Ok(split_nul_records(raw, count, "refs")?
        .iter()
        .map(|fields| row(fields, with_subject))
        .collect())
}

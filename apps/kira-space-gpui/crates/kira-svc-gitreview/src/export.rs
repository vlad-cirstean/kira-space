//! Comments as the text a person pastes to an agent.

use std::fmt::Write as _;

use kira_svc_gitclient::short_sha;
use kira_wire::gitreview::CommentAnchor;
use kira_wire::gitsession::CommentEntry;

/// By path, then the narrower range first, then age: the order of the list and the export.
pub fn sort_anchored(comments: &mut [CommentEntry]) {
    comments.sort_by(|a, b| {
        (&a.path, a.range.start, a.range.end, a.created_at, &a.id).cmp(&(
            &b.path,
            b.range.start,
            b.range.end,
            b.created_at,
            &b.id,
        ))
    });
}

fn line(out: &mut String, prefix: &str, text: &str) {
    let whole = format!("{prefix}{text}");
    out.push_str(whole.trim_end_matches([' ', '\t']));
    out.push('\n');
}

/// `comments` in [`sort_anchored`] order; empty for none.
pub fn format_comments(branch: &str, comments: &[CommentEntry]) -> String {
    let noun = match comments.len() {
        0 => return String::new(),
        1 => "comment",
        _ => "comments",
    };
    let mut out = format!(
        "Review comments \u{2014} {branch} ({} {noun})\n\n",
        comments.len()
    );
    for (at, comment) in comments.iter().enumerate() {
        if at > 0 {
            out.push('\n');
        }
        // Writing to a `String` does not fail.
        write!(out, "{}:{}", comment.path, comment.range.start).ok();
        if comment.range.end != comment.range.start {
            write!(out, "-{}", comment.range.end).ok();
        }
        let sha = short_sha(&comment.anchor_sha);
        if comment.anchor == CommentAnchor::REMOVED {
            write!(
                out,
                "  [these lines no longer exist on {branch}; shown as of {sha}]"
            )
            .ok();
        } else if comment.anchor == CommentAnchor::UNCOMMITTED {
            out.push_str("  [uncommitted; lines as of the worktree]");
        } else if comment.anchor == CommentAnchor::STALE {
            write!(
                out,
                "  [lines as of {sha}; {branch}'s history was rewritten since]"
            )
            .ok();
        }
        if comment.kind == "question" {
            out.push_str("  [question]");
        }
        if comment.state == "addressed" {
            out.push_str("  [addressed]");
        }
        out.push('\n');
        for text in comment.body.split('\n') {
            line(&mut out, "  ", text);
        }
        for reply in &comment.replies {
            let author = if reply.author == "user" {
                "  User: "
            } else {
                "  Agent: "
            };
            for (at, text) in reply.body.split('\n').enumerate() {
                line(&mut out, if at == 0 { author } else { "    " }, text);
            }
        }
    }
    out
}

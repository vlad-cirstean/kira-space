//! The status bar's blame readout for the cursor line. Several editors can exist at once, so a
//! token marks the owner: a late teardown of the outgoing tab must not blank a later claim.

use std::rc::Rc;

/// `blame.line` sentinel for a line in no commit yet.
pub const UNCOMMITTED_SHA: &str = "0000000000000000000000000000000000000000";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BlameLine {
    #[default]
    None,
    Uncommitted {
        line: u32,
    },
    Resolved {
        line: u32,
        sha: String,
        author: String,
        author_time_seconds: i64,
        summary: String,
    },
}

/// A commit subject on one line, at most 120 characters, so it never widens the scrollbar.
pub fn clamp_subject(summary: &str) -> String {
    let normalized = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() > 120 {
        let head: String = normalized.chars().take(119).collect();
        format!("{head}…")
    } else {
        normalized
    }
}

type Reveal = Rc<dyn Fn(&str)>;

#[derive(Default)]
pub struct BlameStatus {
    pub status: BlameLine,
    /// Set by the owner; called with the shown sha. `None` shows the item disabled.
    reveal: Option<Reveal>,
    owner: u64,
    next: u64,
}

impl BlameStatus {
    /// Claims the readout (on mount and on editor focus); every publish and release must present
    /// the returned token.
    pub fn claim(&mut self, reveal: Option<Reveal>) -> u64 {
        self.next += 1;
        self.owner = self.next;
        self.reveal = reveal;
        self.owner
    }

    pub fn publish(&mut self, token: u64, status: BlameLine) {
        if token == self.owner {
            self.status = status;
        }
    }

    /// No-op unless `token` still owns the readout.
    pub fn release(&mut self, token: u64) {
        if token != self.owner {
            return;
        }
        self.owner = 0;
        self.status = BlameLine::None;
        self.reveal = None;
    }

    pub fn can_reveal(&self) -> bool {
        self.reveal.is_some()
    }

    pub fn reveal(&self, sha: &str) {
        if let Some(reveal) = &self.reveal {
            reveal(sha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_release_does_not_blank_a_newer_claim() {
        let mut status = BlameStatus::default();
        let old = status.claim(None);
        let new = status.claim(None);
        status.publish(new, BlameLine::Uncommitted { line: 3 });
        status.publish(old, BlameLine::None);
        status.release(old);
        assert_eq!(status.status, BlameLine::Uncommitted { line: 3 });
        status.release(new);
        assert_eq!(status.status, BlameLine::None);
    }

    #[test]
    fn subject_collapses_whitespace_and_clamps() {
        assert_eq!(clamp_subject("  a \n  b\t"), "a b");
        let long = "x".repeat(130);
        let out = clamp_subject(&long);
        assert_eq!(out.chars().count(), 120);
        assert!(out.ends_with('…'));
    }
}

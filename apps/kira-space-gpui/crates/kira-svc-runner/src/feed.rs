//! What a pipe session's records become: whole lines, and one notice of lost output.

use std::collections::HashMap;

use kira_runner_journal::Kind;
use kira_runner_proto::payload::LinePayload;

/// A line this long goes on in pieces, so a child that writes no newline cannot grow the buffer.
const HELD_MAX: usize = 16 << 20;

/// Joins the chunks of a long line, each stream on its own.
#[derive(Default)]
pub struct LineFeed {
    held: HashMap<u8, Vec<u8>>,
}

impl LineFeed {
    /// The bytes to write for the payload's stream: a whole line with its newline, or `None`
    /// while the line goes on.
    pub fn push(&mut self, line: LinePayload) -> Option<Vec<u8>> {
        let held = self.held.entry(line.stream).or_default();
        held.extend_from_slice(&line.text);
        if !line.partial {
            held.push(b'\n');
        } else if held.len() < HELD_MAX {
            return None;
        }
        Some(std::mem::take(held))
    }
}

/// Reports once that the records read skip any: output the runner dropped while this process was
/// away, or a gap the journal wrote.
pub struct GapFeed {
    next: u64,
    told: bool,
}

impl GapFeed {
    /// `last` is the sequence number applied before this follow.
    pub fn new(last: u64) -> Self {
        Self {
            next: last.saturating_add(1),
            told: false,
        }
    }

    /// True for the one record that shows the loss.
    pub fn lost(&mut self, seq: u64, kind: u8) -> bool {
        let lost = !self.told && (seq > self.next || kind == Kind::Gap as u8);
        self.told |= lost;
        self.next = seq.saturating_add(1);
        lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(stream: u8, text: &str, partial: bool) -> LinePayload {
        LinePayload {
            stream,
            partial,
            text: text.into(),
            at: 0,
        }
    }

    #[test]
    fn chunks_of_two_streams_join_on_their_own() {
        let mut feed = LineFeed::default();
        assert_eq!(feed.push(chunk(1, "ab", true)), None);
        assert_eq!(feed.push(chunk(2, "x", true)), None);
        assert_eq!(feed.push(chunk(1, "cd", false)), Some(b"abcd\n".to_vec()));
        assert_eq!(feed.push(chunk(2, "y", false)), Some(b"xy\n".to_vec()));
        assert_eq!(feed.push(chunk(1, "", false)), Some(b"\n".to_vec()));
    }

    #[test]
    fn a_loss_is_told_once() {
        let mut feed = GapFeed::new(3);
        assert!(!feed.lost(4, Kind::Line as u8));
        assert!(feed.lost(9, Kind::Line as u8));
        assert!(!feed.lost(20, Kind::Gap as u8));
        assert!(GapFeed::new(0).lost(1, Kind::Gap as u8));
    }
}

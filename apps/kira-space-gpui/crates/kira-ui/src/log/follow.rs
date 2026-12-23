//! Follow-tail rule: a reader at the bottom stays there as lines arrive; scrolling up pauses.

/// Whether a log pins itself to its newest line.
#[derive(Clone, Copy, Debug)]
pub struct FollowTail {
    following: bool,
    seen: usize,
}

impl Default for FollowTail {
    fn default() -> Self {
        Self {
            following: true,
            seen: 0,
        }
    }
}

impl FollowTail {
    /// Reads the scroller before a render. `at_end` is `None` before the first layout. When lines
    /// arrived since the last read the scroller shows an old bottom, so it is not trusted then.
    pub fn observe(&mut self, lines: usize, at_end: Option<bool>) {
        let grew = lines != self.seen;
        self.seen = lines;
        if !grew && let Some(at_end) = at_end {
            self.following = at_end;
        }
    }

    /// No render has read a line count yet.
    pub fn unseen(&self) -> bool {
        self.seen == 0
    }

    pub fn following(&self) -> bool {
        self.following
    }

    /// The reader asked for the newest line.
    pub fn resume(&mut self) {
        self.following = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_up_pauses_and_growth_alone_does_not() {
        let mut tail = FollowTail::default();
        tail.observe(10, Some(true));
        assert!(tail.following());
        tail.observe(11, Some(false));
        assert!(tail.following(), "new lines leave the old bottom behind");
        tail.observe(11, Some(false));
        assert!(!tail.following());
        tail.observe(12, Some(false));
        assert!(!tail.following());
        tail.resume();
        tail.observe(12, Some(true));
        assert!(tail.following());
    }
}

//! Completion of a delivered prompt: a submit starts a turn, the next stop ends it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    Submit,
    Stop,
    SessionEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stopped,
    Ended,
}

#[derive(Debug)]
pub struct Watch {
    pub terminal_id: String,
    submitted: bool,
    seen_live: bool,
}

impl Watch {
    /// `require_submit` ignores the stop of a turn already running; a launch passes `false`.
    pub fn new(terminal_id: String, require_submit: bool) -> Self {
        Self {
            terminal_id,
            submitted: !require_submit,
            seen_live: false,
        }
    }

    pub fn hook(&mut self, hook: Hook) -> Option<Outcome> {
        match hook {
            Hook::Submit => {
                self.submitted = true;
                None
            }
            Hook::Stop => self.submitted.then_some(Outcome::Stopped),
            Hook::SessionEnd => Some(Outcome::Ended),
        }
    }

    /// A launch not yet listed is not over: only a terminal seen live, then absent, is.
    pub fn live(&mut self, live: bool) -> Option<Outcome> {
        if live {
            self.seen_live = true;
            return None;
        }
        self.seen_live.then_some(Outcome::Ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_counts_only_after_the_delivered_prompt_submits() {
        let mut watch = Watch::new("t".into(), true);
        assert_eq!(watch.hook(Hook::Stop), None);
        assert_eq!(watch.hook(Hook::Submit), None);
        assert_eq!(watch.hook(Hook::Stop), Some(Outcome::Stopped));
        assert_eq!(
            Watch::new("t".into(), false).hook(Hook::Stop),
            Some(Outcome::Stopped)
        );
    }

    #[test]
    fn a_terminal_is_over_only_once_seen_live_then_absent() {
        let mut watch = Watch::new("t".into(), false);
        assert_eq!(watch.live(false), None);
        assert_eq!(watch.live(true), None);
        assert_eq!(watch.live(false), Some(Outcome::Ended));
    }
}

//! The typing gate: a prompt dialog waits while the user typed into a text surface moments ago and
//! still sits in it.

use std::time::Duration;

use gpui::App;
use jiff::Timestamp;

use crate::clock::Clock;

/// Quiet time after the last key before a prompt may take the screen: past a sentence, short of
/// the 10 minute answer wait.
pub const PROMPT_QUIET: Duration = Duration::from_millis(4000);

#[derive(Default)]
pub struct PromptGate {
    last_key: Option<Timestamp>,
    in_text_surface: bool,
}

impl PromptGate {
    /// Where focus is now: an editor, a terminal or a text field.
    pub fn set_focus_in_text_surface(&mut self, yes: bool) {
        self.in_text_surface = yes;
    }

    /// A key went to `target_is_text_surface`.
    pub fn note_key(&mut self, target_is_text_surface: bool, cx: &App) {
        if target_is_text_surface {
            self.last_key = Some(Clock::now(cx));
        }
    }

    pub fn typing(&self, cx: &App) -> bool {
        let Some(at) = self.last_key else {
            return false;
        };
        self.in_text_surface
            && Clock::now(cx).duration_since(at).as_millis() < PROMPT_QUIET.as_millis() as i128
    }
}

/// `ready` turns true once the request is wanted and the user is not typing. It stays true until
/// the request drops or changes.
#[derive(Default)]
pub struct GatedOpen {
    wanted: Option<String>,
    ready: bool,
}

impl GatedOpen {
    pub fn ready(&self) -> bool {
        self.ready
    }

    /// `want` names the request now waiting, `None` when none does.
    pub fn update(&mut self, want: Option<&str>, typing: bool) {
        if want.is_none() || self.wanted.as_deref() != want {
            self.ready = false;
        }
        self.wanted = want.map(str::to_owned);
        if want.is_some() && !typing {
            self.ready = true;
        }
    }

    /// Opens now, past the gate.
    pub fn force(&mut self) {
        if self.wanted.is_some() {
            self.ready = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GatedOpen;

    #[test]
    fn a_prompt_waits_for_typing_to_stop_and_a_new_one_waits_again() {
        let mut gate = GatedOpen::default();
        gate.update(Some("a"), true);
        assert!(!gate.ready());
        gate.update(Some("a"), false);
        assert!(gate.ready());
        gate.update(Some("a"), true);
        assert!(gate.ready());
        gate.update(Some("b"), true);
        assert!(!gate.ready());
        gate.force();
        assert!(gate.ready());
        gate.update(None, false);
        assert!(!gate.ready());
    }
}

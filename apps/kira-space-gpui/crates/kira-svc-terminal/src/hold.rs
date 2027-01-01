//! Where one terminal's output goes: to its window, or held while it moves to another one. Pure
//! and synchronous; `end` is the count of all bytes the terminal gave, which orders a held replay
//! against live events.

use std::collections::VecDeque;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use kira_wire::terminal::AdoptResult;

use crate::backend::Exit;

/// The most a hold keeps; older output is dropped and the adopter told.
const HELD_MAX: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    AlreadyMoving,
    NotHeld,
    NotOwner,
}

impl std::fmt::Display for MoveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AlreadyMoving => "terminal is already moving",
            Self::NotHeld => "terminal is not being moved",
            Self::NotOwner => "terminal belongs to another window",
        })
    }
}

impl std::error::Error for MoveError {}

/// One event to send to a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub window: String,
    pub data: Bytes,
    pub end: i64,
    /// Set on the last one.
    pub exit: Option<Exit>,
}

#[derive(Default)]
struct Held {
    /// The window the hold ends in; `Some("")` while no window owns the terminal.
    target: Option<String>,
    chunks: VecDeque<Bytes>,
    len: usize,
    /// Bytes produced while held, dropped ones included.
    total: usize,
    truncated: bool,
}

impl Held {
    fn push(&mut self, data: Bytes) {
        if data.is_empty() {
            return;
        }
        self.total += data.len();
        self.len += data.len();
        self.chunks.push_back(data);
        while self.len > HELD_MAX {
            let over = self.len - HELD_MAX;
            let Some(oldest) = self.chunks.front_mut() else {
                break;
            };
            let cut = over.min(oldest.len());
            let rest = oldest.split_off(cut);
            self.len -= cut;
            self.truncated = true;
            if rest.is_empty() {
                self.chunks.pop_front();
            } else {
                *oldest = rest;
            }
        }
    }

    fn joined(&self) -> Bytes {
        let mut out = Vec::with_capacity(self.len);
        for chunk in &self.chunks {
            out.extend_from_slice(chunk);
        }
        out.into()
    }
}

enum State {
    Live,
    Holding(Held),
    /// Held, with the exit the terminal ended with meanwhile.
    Ended(Held, Exit),
}

pub struct Hold {
    window: String,
    /// Bytes sent or handed over.
    end: i64,
    state: State,
}

impl Hold {
    pub fn new(window: &str) -> Self {
        Self {
            window: window.to_owned(),
            end: 0,
            state: State::Live,
        }
    }

    /// A finished batch, with the exit on the last one. What is returned is sent now.
    pub fn take(&mut self, data: Bytes, exit: Option<Exit>) -> Option<Delivery> {
        match &mut self.state {
            State::Live => Some(self.deliver(data, exit)),
            State::Holding(held) => {
                held.push(data);
                if let Some(exit) = exit {
                    self.state = State::Ended(std::mem::take(held), exit);
                }
                None
            }
            // Nothing follows an exit.
            State::Ended(..) => None,
        }
    }

    fn deliver(&mut self, data: Bytes, exit: Option<Exit>) -> Delivery {
        self.end += count(data.len());
        Delivery {
            window: self.window.clone(),
            data,
            end: self.end,
            exit,
        }
    }

    fn held(&self) -> Option<&Held> {
        match &self.state {
            State::Live => None,
            State::Holding(held) | State::Ended(held, _) => Some(held),
        }
    }

    /// The window the terminal belongs to, or is about to.
    fn owner(&self) -> &str {
        self.held()
            .and_then(|held| held.target.as_deref())
            .unwrap_or(&self.window)
    }

    /// Stops sending; answers what the window already got.
    pub fn hold(&mut self) -> Result<i64, MoveError> {
        match self.state {
            State::Live => {
                self.state = State::Holding(Held::default());
                Ok(self.end)
            }
            _ => Err(MoveError::AlreadyMoving),
        }
    }

    /// What is held now.
    pub fn output(&self) -> Bytes {
        self.held().map(Held::joined).unwrap_or_default()
    }

    /// A hold ends in `window` at [`Hold::adopt`]; a live terminal sends there from now on.
    pub fn reown(&mut self, window: &str) {
        match &mut self.state {
            State::Live => window.clone_into(&mut self.window),
            State::Holding(held) | State::Ended(held, _) => held.target = Some(window.to_owned()),
        }
    }

    /// [`Hold::reown`] of a terminal that ended while held, which `from` must own.
    pub fn reown_ended(&mut self, from: &str, to: &str) -> bool {
        let owned = matches!(self.state, State::Ended(..)) && self.owner() == from;
        if owned {
            self.reown(to);
        }
        owned
    }

    /// Ends the hold in `window`, which the terminal was given to, and hands over what it held.
    pub fn adopt(&mut self, window: &str) -> Result<AdoptResult, MoveError> {
        let (held, exit) = match &self.state {
            State::Live => return Err(MoveError::NotHeld),
            State::Holding(held) => (held, None),
            State::Ended(held, exit) => (held, Some(exit)),
        };
        if held.target.as_deref() != Some(window) {
            return Err(MoveError::NotOwner);
        }
        self.end += count(held.total);
        let result = AdoptResult {
            data: STANDARD.encode(held.joined()),
            end: self.end,
            truncated: held.truncated,
            exited: exit.is_some(),
            exit_code: exit.map(Exit::code),
            error: exit.map(|exit| exit.error().to_owned()).unwrap_or_default(),
        };
        window.clone_into(&mut self.window);
        self.state = State::Live;
        Ok(result)
    }

    /// Ends a hold in the window that held it. What is returned is sent now.
    pub fn release(&mut self) -> Option<Delivery> {
        let (held, exit) = match std::mem::replace(&mut self.state, State::Live) {
            State::Live => return None,
            State::Holding(held) => (held, None),
            State::Ended(held, exit) => (held, Some(exit)),
        };
        let data = held.joined();
        // The dropped bytes count as sent.
        self.end += count(held.total - data.len());
        if data.is_empty() && exit.is_none() {
            return None;
        }
        Some(self.deliver(data, exit))
    }

    /// Drops a hold that was to end in `window`, which is closed. True when the terminal had ended,
    /// so nothing of it is left.
    pub fn forget(&mut self, window: &str) -> bool {
        if self.held().is_none() || self.owner() != window {
            return false;
        }
        let ended = matches!(self.state, State::Ended(..));
        self.state = State::Live;
        ended
    }
}

fn count(bytes: usize) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(data: &str) -> Vec<u8> {
        STANDARD.decode(data).unwrap()
    }

    fn chunk(n: usize) -> Bytes {
        format!("<{n:06}>").into()
    }

    #[test]
    fn the_stream_is_exact_across_a_hold_and_an_adopt() {
        let mut hold = Hold::new("a");
        let mut got = Vec::new();
        let mut before = 0;
        for n in 0..30 {
            if n == 10 {
                before = hold.hold().unwrap();
                hold.reown("b");
            }
            if n == 20 {
                let adopted = hold.adopt("b").unwrap();
                let data = decoded(&adopted.data);
                assert_eq!(adopted.end - before, count(data.len()));
                got.extend(data);
            }
            if let Some(sent) = hold.take(chunk(n), None) {
                assert_eq!(sent.window, if n < 10 { "a" } else { "b" });
                got.extend_from_slice(&sent.data);
                assert_eq!(sent.end, count(got.len()));
            }
        }
        let want: Vec<u8> = (0..30).flat_map(|n| chunk(n).to_vec()).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn a_full_hold_drops_the_oldest_and_still_counts_it() {
        let mut hold = Hold::new("a");
        hold.hold().unwrap();
        hold.reown("b");
        let size = 300 * 1024;
        for n in 0..5u8 {
            hold.take(vec![n; size].into(), None);
        }
        let adopted = hold.adopt("b").unwrap();
        let data = decoded(&adopted.data);
        assert!(adopted.truncated);
        assert_eq!(data.len(), HELD_MAX);
        assert_eq!(data.last(), Some(&4));
        assert_eq!(adopted.end, count(5 * size));
    }

    #[test]
    fn a_release_replays_to_the_old_window() {
        let mut hold = Hold::new("a");
        hold.hold().unwrap();
        assert_eq!(hold.take("held".into(), None), None);
        let sent = hold.release().unwrap();
        assert_eq!(
            (sent.window.as_str(), &sent.data[..], sent.end),
            ("a", &b"held"[..], 4)
        );
        assert_eq!(hold.release(), None);
    }

    #[test]
    fn a_foreign_window_and_a_second_hold_are_refused() {
        let mut hold = Hold::new("a");
        assert_eq!(hold.adopt("a"), Err(MoveError::NotHeld));
        hold.hold().unwrap();
        hold.reown("b");
        assert_eq!(hold.adopt("a"), Err(MoveError::NotOwner));
        assert_eq!(hold.hold(), Err(MoveError::AlreadyMoving));
        assert!(!hold.forget("a"));
        assert!(!hold.forget("b"));
        assert_eq!(hold.adopt("b"), Err(MoveError::NotHeld));
    }

    #[test]
    fn an_unowned_terminal_that_ended_goes_to_who_claims_it() {
        let mut hold = Hold::new("a");
        hold.hold().unwrap();
        hold.reown("");
        hold.take("tail".into(), Some(Exit::Detached));
        assert!(!hold.reown_ended("a", "b"));
        assert!(hold.reown_ended("", "b"));
        let adopted = hold.adopt("b").unwrap();
        assert!(adopted.exited);
        assert_eq!(decoded(&adopted.data), b"tail");
    }
}

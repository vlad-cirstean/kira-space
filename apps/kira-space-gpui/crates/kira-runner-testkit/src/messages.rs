//! Duplicates records and reorders them inside a window, between the client's decode and its
//! dispatch. The client trusts its link's order, so a late record below the applied number is
//! dropped: a scenario asserts a strictly increasing view without repeats, not completeness.

use std::collections::HashMap;
use std::mem;
use std::sync::Mutex;

use fastrand::Rng;
use kira_base::sync::lock;
use kira_runner_proto::Message;
use kira_runner_proto::message::Record;

struct State {
    rng: Rng,
    held: HashMap<String, Vec<Record>>,
}

pub struct Injector {
    /// Records held and shuffled together; 0 or 1 keeps the order.
    window: usize,
    /// The chance of a record arriving twice.
    duplicate: f64,
    state: Mutex<State>,
}

impl Injector {
    pub fn new(seed: u64, window: usize, duplicate: f64) -> Self {
        Self {
            window,
            duplicate,
            state: Mutex::new(State {
                rng: Rng::with_seed(seed),
                held: HashMap::new(),
            }),
        }
    }

    /// What the client sees in place of `message`. Held records leave when the window fills and
    /// before the session's `Detached`.
    pub fn intercept(&self, message: Message) -> Vec<Message> {
        let mut state = lock(&self.state);
        let mut out = Vec::new();
        match message {
            Message::Record(record) if self.window <= 1 => {
                self.emit(&mut state.rng, &mut out, record);
            }
            Message::Record(record) => {
                let session = record.session.clone();
                let held = state.held.entry(session.clone()).or_default();
                held.push(record);
                if held.len() >= self.window {
                    self.release(&mut state, &session, &mut out);
                }
            }
            Message::Detached(detached) => {
                self.release(&mut state, &detached.session, &mut out);
                out.push(Message::Detached(detached));
            }
            other => out.push(other),
        }
        out
    }

    fn release(&self, state: &mut State, session: &str, out: &mut Vec<Message>) {
        let mut held = state
            .held
            .get_mut(session)
            .map(mem::take)
            .unwrap_or_default();
        state.rng.shuffle(&mut held);
        for record in held {
            self.emit(&mut state.rng, out, record);
        }
    }

    fn emit(&self, rng: &mut Rng, out: &mut Vec<Message>, record: Record) {
        if rng.f64() < self.duplicate {
            out.push(Message::Record(record.clone()));
        }
        out.push(Message::Record(record));
    }
}

//! The Go program behind the Rust backend: data calls, the engine stream and its events go through.

use std::sync::Arc;

use kira_backend::message::Event;
use kira_backend::{Backend, Pump};

/// Channels that speak of the whole backend, or belong to the doors between the two halves: from
/// the Go program alone they would say something untrue to a window.
const HELD_BACK: [&str; 2] = ["shell:", "door:"];

#[derive(Clone)]
pub struct Upstream(pub(crate) Arc<dyn Backend>);

impl Upstream {
    /// Nothing else may receive from `backend`'s events, or order is lost.
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self(backend)
    }

    /// What moves this program's events onto `events`.
    pub(crate) fn pump(&self, events: async_channel::Sender<Event>) -> Pump {
        Pump::filtered(self.0.events(), events, |event| {
            let held = HELD_BACK
                .iter()
                .any(|prefix| event.channel.starts_with(prefix));
            if held {
                tracing::info!(
                    scope = "upstream",
                    channel = event.channel.as_str(),
                    "data program event not passed on"
                );
            }
            !held
        })
    }
}

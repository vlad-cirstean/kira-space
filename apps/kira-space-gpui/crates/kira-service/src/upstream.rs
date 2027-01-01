//! The Go program behind the Rust backend: data calls, the engine stream and its events go through.

use std::sync::Arc;

use kira_backend::message::Event;
use kira_backend::{Backend, Pump, is_door_call};
use tokio::sync::mpsc;

/// Channels that speak of the whole backend: from the Go program alone they would say something
/// untrue to a window.
const HELD_BACK: &str = "shell:";

#[derive(Clone)]
pub struct Upstream(pub(crate) Arc<dyn Backend>);

impl Upstream {
    /// Nothing else may receive from `backend`'s events, or order is lost.
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self(backend)
    }

    /// What moves this program's events onto `events`.
    /// A door notice goes to `notices`, in the order the program sent it, and to no window.
    pub(crate) fn pump(
        &self,
        events: async_channel::Sender<Event>,
        notices: mpsc::UnboundedSender<Event>,
    ) -> Pump {
        Pump::filtered(self.0.events(), events, move |event| {
            if is_door_call(&event.channel) {
                // It fails only once the backend has stopped.
                notices.send(event.clone()).ok();
                return false;
            }
            let held = event.channel.starts_with(HELD_BACK);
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

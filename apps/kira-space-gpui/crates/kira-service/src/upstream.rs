//! The Go program behind the Rust backend: data calls, the engine stream and its events go through.

use std::sync::Arc;

use kira_backend::message::Event;
use kira_backend::relay::RESTARTED;
use kira_backend::{Backend, Call, Pump, is_door_call};
use kira_wire::Json;
use tokio::sync::mpsc;

use crate::door::{Loss, Notice};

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

    /// A call a service of this process passes on by itself, for a method it answers only for
    /// some arguments.
    pub fn call(&self, method: &str, args: Json) -> Call<Json> {
        self.0.call_raw(method, args)
    }

    /// What moves this program's events onto `events`.
    /// A door notice and a restart go to `notices`, in the order the program sent them, and to no
    /// window.
    pub(crate) fn pump(
        &self,
        events: async_channel::Sender<Event>,
        notices: mpsc::UnboundedSender<Notice>,
    ) -> Pump {
        Pump::filtered(self.0.events(), events, move |event| {
            if is_door_call(&event.channel) {
                // It fails only once the backend has stopped.
                notices.send(Notice::Door(event.clone())).ok();
                return false;
            }
            if event.channel == RESTARTED.name() {
                notices.send(Notice::Lost(Loss::Restarted)).ok();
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

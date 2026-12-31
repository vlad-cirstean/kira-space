//! Push events to the app, on the one queue that also carries the Go program's.

use kira_backend::message::Event;
use kira_wire::Channel;
use serde::Serialize;

/// Cheap to clone. An event emitted before a handler returns is queued before its result.
#[derive(Clone)]
pub struct Emitter(pub(crate) async_channel::Sender<Event>);

impl Emitter {
    /// To every window.
    pub fn emit<T: Serialize>(&self, channel: Channel<T>, payload: T) {
        self.send(channel, None, false, &payload);
    }

    /// To the window of `window` only.
    pub fn emit_to<T: Serialize>(&self, window: &str, channel: Channel<T>, payload: T) {
        self.send(channel, Some(window.to_owned()), false, &payload);
    }

    /// To the focused window only.
    pub fn emit_focused<T: Serialize>(&self, channel: Channel<T>, payload: T) {
        self.send(channel, None, true, &payload);
    }

    fn send<T: Serialize>(
        &self,
        channel: Channel<T>,
        window: Option<String>,
        focused: bool,
        payload: &T,
    ) {
        let Ok(payload) = serde_json::to_value(payload) else {
            tracing::error!(
                scope = "events",
                channel = channel.name(),
                "event not encoded"
            );
            return;
        };
        // It fails only when the backend has stopped.
        self.0
            .try_send(Event {
                channel: channel.name().to_owned(),
                window,
                focused,
                payload,
            })
            .ok();
    }
}

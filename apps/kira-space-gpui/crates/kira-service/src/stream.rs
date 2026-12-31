//! The service's end of a stream the app opened.

use kira_backend::{StreamError, StreamSink};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Messages of the app held for a handler that is busy; `send` of the app then blocks.
const QUEUED: usize = 64;

/// Dropping it closes the app's side.
pub struct ServerStream {
    received: mpsc::Receiver<Vec<u8>>,
    to_app: async_channel::Sender<Vec<u8>>,
}

impl ServerStream {
    /// The next message of the app; `None` once it closed the stream.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        self.received.recv().await
    }

    pub fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        self.to_app
            .try_send(message)
            .map_err(|_| StreamError::Closed)
    }
}

/// The app's end of the same stream. Its close cancels the handler's context.
pub(crate) struct Sink {
    received: std::sync::Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    limit: usize,
    closed: CancellationToken,
}

impl StreamSink for Sink {
    fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        if message.len() > self.limit {
            return Err(StreamError::TooLarge);
        }
        let to = self
            .received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(to) = to else {
            return Err(StreamError::Closed);
        };
        to.blocking_send(message).map_err(|_| StreamError::Closed)
    }

    fn close(&self) {
        self.received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        self.closed.cancel();
    }
}

/// The two ends: `to_app` is the queue the app reads.
pub(crate) fn pair(
    limit: usize,
    closed: CancellationToken,
) -> (
    Sink,
    impl FnOnce(async_channel::Sender<Vec<u8>>) -> ServerStream,
) {
    let (from_app, received) = mpsc::channel(QUEUED);
    let sink = Sink {
        received: std::sync::Mutex::new(Some(from_app)),
        limit,
        closed,
    };
    (sink, move |to_app| ServerStream { received, to_app })
}

//! The service's end of a stream the app opened.

use kira_backend::{StreamError, StreamSink};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Messages of the app held for a handler that is busy; `send` of the app then blocks.
const QUEUED: usize = 64;

/// Dropping it closes the app's side.
///
/// The handler's context ends when the app closes the stream. With messages still queued it ends
/// only once [`ServerStream::recv`] gave `None`, so that none is lost: read to `None`.
pub struct ServerStream {
    received: mpsc::Receiver<Vec<u8>>,
    to_app: async_channel::Sender<Vec<u8>>,
    limit: usize,
    closed: CancellationToken,
}

impl ServerStream {
    /// The next message of the app; `None` once it closed the stream.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        let message = self.received.recv().await;
        if message.is_none() {
            self.closed.cancel();
        }
        message
    }

    pub fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        if message.len() > self.limit {
            return Err(StreamError::TooLarge);
        }
        self.to_app
            .try_send(message)
            .map_err(|_| StreamError::Closed)
    }
}

/// The app's end of the same stream.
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
        let open = self
            .received
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        // With messages queued, the handler's `recv` cancels once it has them all.
        if open.is_some_and(|to| to.capacity() == to.max_capacity()) {
            self.closed.cancel();
        }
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
        closed: closed.clone(),
    };
    (sink, move |to_app| ServerStream {
        received,
        to_app,
        limit,
        closed,
    })
}

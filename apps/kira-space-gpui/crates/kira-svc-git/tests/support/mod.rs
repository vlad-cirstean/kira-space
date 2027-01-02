//! The app's end of the graph stream.

use std::sync::Arc;
use std::time::Duration;

use kira_backend::message::StreamName;
use kira_backend::{Backend, Stream};
use kira_service::{Ctx, testkit};
use serde_json::Value;

pub(crate) const WAIT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(100);

pub(crate) struct Wire {
    pub(crate) backend: Arc<dyn Backend>,
    ctx: Ctx,
    stream: Arc<Stream>,
}

impl Wire {
    pub(crate) fn open(backend: Arc<dyn Backend>, ctx: Ctx) -> Self {
        let stream = Arc::new(backend.open_stream(StreamName::GitGraph).unwrap());
        Self {
            backend,
            ctx,
            stream,
        }
    }

    pub(crate) fn send(&self, frame: &Value) {
        self.stream
            .send(serde_json::to_vec(frame).unwrap())
            .unwrap();
    }

    fn receive(&self, within: Duration) -> Option<Vec<u8>> {
        let stream = self.stream.clone();
        let received = testkit::wait(&self.ctx, async move {
            tokio::time::timeout(within, stream.recv()).await.ok()
        });
        received.unwrap()?
    }

    /// The next frame: its header and, for a chunk, its packed rows.
    pub(crate) fn next(&self) -> (Value, Vec<u8>) {
        let frame = self.receive(WAIT).expect("no frame");
        let (header, blob) = match frame.split_first() {
            Some((0, rest)) => {
                let (length, rest) = rest.split_at(4);
                let length = u32::from_be_bytes(length.try_into().unwrap()) as usize;
                rest.split_at(length)
            }
            _ => (frame.as_slice(), &[][..]),
        };
        (serde_json::from_slice(header).unwrap(), blob.to_vec())
    }

    pub(crate) fn quiet(&self) {
        assert_eq!(self.receive(QUIET), None, "a frame nothing asked for");
    }

    /// Drops the app's end and keeps the backend.
    pub(crate) fn close(self) -> Arc<dyn Backend> {
        self.backend
    }
}

//! How the desktop reaches a runner daemon. A link is any byte stream; [`Transport::dial`] is
//! called again for every reconnect.

mod process;

use std::io;
use std::path::PathBuf;
use std::pin::Pin;

use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;

use crate::Driver;

pub use process::{LinkStderr, ProcessLink, STDERR_CAP};

/// Ends a link in order.
pub type Closing = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A byte stream between the desktop and a daemon. A mux session that ends, and a failed client
/// handshake, close it.
pub trait ByteStream: AsyncRead + AsyncWrite + Send + Unpin + 'static {
    /// Ends the link and waits for what it holds. Dropping it ends it without waiting.
    fn close(self: Box<Self>) -> Closing {
        Box::pin(async move { drop(self) })
    }
}

impl ByteStream for UnixStream {}

/// An in-memory link.
impl ByteStream for DuplexStream {}

pub type Link = Box<dyn ByteStream>;

impl ByteStream for Link {
    fn close(self: Box<Self>) -> Closing {
        ByteStream::close(*self)
    }
}

/// An open link and the work behind it, which the caller runs for as long as the link.
pub struct Dialed {
    pub link: Link,
    pub driver: Driver,
}

pub type Dial<'a> = Pin<Box<dyn Future<Output = io::Result<Dialed>> + Send + 'a>>;

pub trait Transport: Send + Sync {
    /// Opens a link. `cancel` ends the attempt; an open link outlives it.
    fn dial<'a>(&'a self, cancel: &'a CancellationToken) -> Dial<'a>;

    /// `local`, later `docker:<host>` and `ssh:<host>`.
    fn name(&self) -> &str;
}

/// Dials a daemon's unix socket.
#[derive(Clone, Debug)]
pub struct UnixSocket {
    pub path: PathBuf,
}

impl Transport for UnixSocket {
    fn dial<'a>(&'a self, cancel: &'a CancellationToken) -> Dial<'a> {
        Box::pin(async move {
            tokio::select! {
                () = cancel.cancelled() => Err(cancelled()),
                stream = UnixStream::connect(&self.path) => Ok(Dialed {
                    link: Box::new(stream?),
                    driver: Box::pin(std::future::ready(())),
                }),
            }
        })
    }

    fn name(&self) -> &str {
        "local"
    }
}

pub(crate) fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "context canceled")
}

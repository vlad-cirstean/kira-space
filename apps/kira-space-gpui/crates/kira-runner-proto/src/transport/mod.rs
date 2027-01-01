//! How the desktop reaches a runner daemon. A link is any byte stream; [`Transport::dial`] is
//! called again for every reconnect.

use std::io;
use std::path::PathBuf;
use std::pin::Pin;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;

/// A byte stream to a daemon.
pub trait ByteStream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> ByteStream for T {}

pub type Link = Box<dyn ByteStream>;

pub type Dial<'a> = Pin<Box<dyn Future<Output = io::Result<Link>> + Send + 'a>>;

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
                stream = UnixStream::connect(&self.path) => Ok(Box::new(stream?) as Link),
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

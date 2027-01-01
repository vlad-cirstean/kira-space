//! The desktop's end of the MCP proxy.

use std::io;
use std::time::Duration;

use kira_runner_proto::message;
use kira_runner_proto::{relay, write_frame};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::error::Error;
use crate::git::{PACK_GRACE, refuse};

/// Bounds the dial to the desktop's own MCP listener.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Answers an MCP dial the runner opened to this desktop: connects to `addr`, the desktop's own
/// loopback listener for the asked server, and relays bytes unread until either side ends. No
/// address means that server is not running.
pub async fn serve_mcp<S>(
    cancel: &CancellationToken,
    stream: &mut S,
    addr: Option<&str>,
) -> Result<(), Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(addr) = addr.filter(|addr| !addr.is_empty()) else {
        let why = "mcp: the desktop server is not running".to_owned();
        return Err(refuse(stream, message::CODE_UNAVAILABLE, why).await);
    };
    // The link waits for this handler, so a dial never outlives it.
    let connected = tokio::select! {
        () = cancel.cancelled() => {
            Err(io::Error::new(io::ErrorKind::Interrupted, "context canceled"))
        }
        connected = timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)) => {
            connected.unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
        }
    };
    let mut server = match connected {
        Ok(server) => server,
        Err(error) => {
            let why = error.to_string();
            return Err(refuse(stream, message::CODE_UNAVAILABLE, why).await);
        }
    };
    write_frame(stream, &message::McpReady::default().into())
        .await
        .map_err(Error::proto)?;
    relay(stream, &mut server, PACK_GRACE, cancel).await?;
    Ok(())
}

//! Opens a link, before the multiplexer: the client's magic and `Hello`, then the runner's answer.

use std::fmt;
use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::time::timeout;

use crate::frame::{ProtoError, read_frame, write_frame};
use crate::message::{self, Hello, HelloAck, HelloReject, HostInfo, Message};
use crate::transport::ByteStream;

/// Opens every link, before any frame.
pub const MAGIC: &[u8; 8] = b"KIRARUN1";
/// The proto this build speaks. Bump only on a breaking change.
pub const CURRENT_PROTO: u64 = 1;
/// Bounds the whole exchange.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub enum HandshakeError {
    /// The peer is not a kira runner; it gets no answer.
    BadMagic,
    BadHello(String),
    /// The runner's `HelloReject` on the client side, the one sent on the server side.
    Rejected {
        reason: String,
        supported: [u64; 2],
    },
    /// The runner answered with an `Error`.
    Peer(message::Error),
    /// The peer stalled. The link is dropped.
    Timeout,
    Proto {
        during: &'static str,
        error: ProtoError,
    },
    Io(io::Error),
}

impl fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => f.write_str("runner proto: bad magic, peer is not a kira runner"),
            Self::BadHello(why) => write!(f, "runner proto: invalid hello: {why}"),
            Self::Rejected {
                reason,
                supported: [low, high],
            } => write!(
                f,
                "runner handshake rejected: {reason} (runner speaks proto {low}-{high})"
            ),
            Self::Peer(error) => write!(f, "{error}"),
            Self::Timeout => f.write_str("runner handshake: context deadline exceeded"),
            Self::Proto { during, error } => write!(f, "{during}: {error}"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for HandshakeError {}

impl From<io::Error> for HandshakeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ProtoError> for HandshakeError {
    fn from(error: ProtoError) -> Self {
        Self::Proto {
            during: "runner handshake",
            error,
        }
    }
}

/// What a runner answers a `Hello` with.
#[derive(Clone, Debug, Default)]
pub struct ServerInfo {
    pub proto: u64,
    pub runner_version: String,
    pub host: HostInfo,
}

impl Hello {
    /// Whether a client speaking `min_proto..=proto` can talk `proto`.
    pub fn supports(&self, proto: u64) -> bool {
        self.min_proto >= 1 && self.min_proto <= proto && proto <= self.proto
    }

    fn valid_range(&self) -> bool {
        self.min_proto >= 1 && self.min_proto <= self.proto
    }
}

/// The desktop side. The link comes back on success and is closed on any failure, for which its
/// driver must be running.
pub async fn client_handshake<L: ByteStream>(
    mut link: L,
    hello: Hello,
) -> Result<(HelloAck, L), HandshakeError> {
    match offer(&mut link, hello).await {
        Ok(ack) => Ok((ack, link)),
        Err(error) => {
            Box::new(link).close().await;
            Err(error)
        }
    }
}

async fn offer<L>(link: &mut L, hello: Hello) -> Result<HelloAck, HandshakeError>
where
    L: AsyncRead + AsyncWrite + Unpin,
{
    if !hello.valid_range() {
        return Err(HandshakeError::BadHello(format!(
            "proto range {}-{}",
            hello.min_proto, hello.proto
        )));
    }
    timeout(HANDSHAKE_TIMEOUT, greet(link, hello))
        .await
        .map_err(|_| HandshakeError::Timeout)?
}

async fn greet<L>(link: &mut L, hello: Hello) -> Result<HelloAck, HandshakeError>
where
    L: AsyncRead + AsyncWrite + Unpin,
{
    link.write_all(MAGIC).await?;
    let (low, high) = (hello.min_proto, hello.proto);
    let asked = hello.clone();
    write_frame(link, &hello.into()).await?;
    let reply = read_frame(link)
        .await
        .map_err(|error| HandshakeError::Proto {
            during: "read hello reply",
            error,
        })?;
    match reply {
        Message::HelloAck(ack) if asked.supports(ack.proto) => Ok(ack),
        Message::HelloAck(ack) => Err(HandshakeError::BadHello(format!(
            "runner answered proto {} outside {low}-{high}",
            ack.proto
        ))),
        Message::HelloReject(reject) => Err(HandshakeError::Rejected {
            reason: reject.reason,
            supported: reject.supported,
        }),
        Message::Error(error) => Err(HandshakeError::Peer(error)),
        other => Err(HandshakeError::BadHello(format!(
            "unexpected reply type {}",
            other.type_id()
        ))),
    }
}

/// The runner side: the client's `Hello` once accepted, with the link. A refused `Hello` is
/// answered with `HelloReject`.
pub async fn server_handshake<L>(
    mut link: L,
    info: &ServerInfo,
) -> Result<(Hello, L), HandshakeError>
where
    L: AsyncRead + AsyncWrite + Unpin,
{
    let hello = timeout(HANDSHAKE_TIMEOUT, answer(&mut link, info))
        .await
        .map_err(|_| HandshakeError::Timeout)??;
    Ok((hello, link))
}

async fn answer<L>(link: &mut L, info: &ServerInfo) -> Result<Hello, HandshakeError>
where
    L: AsyncRead + AsyncWrite + Unpin,
{
    let mut magic = [0; MAGIC.len()];
    link.read_exact(&mut magic)
        .await
        .map_err(|error| HandshakeError::Proto {
            during: "read magic",
            error: error.into(),
        })?;
    if &magic != MAGIC {
        return Err(HandshakeError::BadMagic);
    }
    let first = match read_frame(link).await {
        Ok(first) => first,
        Err(error) => {
            if let Some(reply) = error.reply() {
                // The refusal is the error; a peer that is gone changes nothing.
                write_frame(link, &reply.into()).await.ok();
            }
            return Err(HandshakeError::Proto {
                during: "read hello",
                error,
            });
        }
    };
    let Message::Hello(hello) = first else {
        let reply = message::Error::unsupported("expected Hello");
        write_frame(link, &reply.into()).await.ok();
        return Err(HandshakeError::BadHello(format!(
            "first frame is type {}",
            first.type_id()
        )));
    };
    if !hello.valid_range() {
        return Err(reject(link, "invalid proto range".into(), info.proto).await);
    }
    if !hello.supports(info.proto) {
        let reason = format!("runner version {} not supported", info.runner_version);
        return Err(reject(link, reason, info.proto).await);
    }
    let ack = HelloAck {
        proto: info.proto,
        runner_version: info.runner_version.clone(),
        host: info.host.clone(),
        ..HelloAck::default()
    };
    write_frame(link, &ack.into()).await?;
    Ok(hello)
}

async fn reject<L>(link: &mut L, reason: String, proto: u64) -> HandshakeError
where
    L: AsyncWrite + Unpin,
{
    let supported = [proto, proto];
    let frame = HelloReject {
        reason: reason.clone(),
        supported,
        ..HelloReject::default()
    };
    write_frame(link, &frame.into()).await.ok();
    HandshakeError::Rejected { reason, supported }
}

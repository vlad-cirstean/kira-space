//! uvarint(length), then one CBOR map.

use std::fmt;
use std::io;

use kira_base::uvarint::{self, PrefixError};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

use crate::message::Message;

/// The largest frame payload in bytes.
pub const MAX_FRAME: usize = 1 << 20;

#[derive(Debug)]
pub enum ProtoError {
    /// The input ended between two frames.
    Closed,
    /// The input ended inside a frame.
    Truncated,
    TooLarge,
    Malformed(String),
    /// A well formed frame of a type not registered. It is consumed, so the link stays usable:
    /// answer it with [`ProtoError::reply`].
    UnknownType(u64),
    Io(io::Error),
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("EOF"),
            Self::Truncated => f.write_str("unexpected EOF"),
            Self::TooLarge => f.write_str("runner proto: frame too large"),
            Self::Malformed(why) => write!(f, "runner proto: malformed frame: {why}"),
            Self::UnknownType(id) => write!(f, "runner proto: unknown message type {id}"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ProtoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<PrefixError> for ProtoError {
    fn from(error: PrefixError) -> Self {
        match error {
            PrefixError::TooLarge => Self::TooLarge,
            PrefixError::Malformed(why) => Self::Malformed(why.into()),
            PrefixError::Truncated => Self::Truncated,
            PrefixError::Io(error) => Self::Io(error),
        }
    }
}

/// An end of input inside a read is a cut frame, as for the length prefix.
impl From<io::Error> for ProtoError {
    fn from(error: io::Error) -> Self {
        PrefixError::from(error).into()
    }
}

impl ProtoError {
    /// The `Error{unsupported}` the peer gets for a frame of an unknown type.
    pub fn reply(&self) -> Option<crate::message::Error> {
        matches!(self, Self::UnknownType(_)).then(|| crate::message::Error::unsupported(self))
    }
}

/// The frame of `message`, length prefix included.
pub fn encode_frame(message: &Message) -> Result<Vec<u8>, ProtoError> {
    let payload = message.encode()?;
    if payload.len() > MAX_FRAME {
        return Err(ProtoError::TooLarge);
    }
    let mut frame = Vec::with_capacity(uvarint::MAX_LEN + payload.len());
    uvarint::push(payload.len() as u64, &mut frame);
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Writes one frame in one write. Callers serialise writers.
pub async fn write_frame<W>(to: &mut W, message: &Message) -> Result<(), ProtoError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    to.write_all(&encode_frame(message)?).await?;
    to.flush().await?;
    Ok(())
}

/// Reads one frame without reading past it, so the bytes behind it can carry the multiplexer.
pub async fn read_frame<R>(from: &mut R) -> Result<Message, ProtoError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    let length = read_length(from).await?;
    if length > MAX_FRAME as u64 {
        return Err(ProtoError::TooLarge);
    }
    if length == 0 {
        return Err(ProtoError::Malformed("empty frame".into()));
    }
    // Grows with the bytes that arrive, so a lying length header costs nothing.
    let mut body = Vec::new();
    (&mut *from).take(length).read_to_end(&mut body).await?;
    if (body.len() as u64) < length {
        return Err(ProtoError::Truncated);
    }
    Message::decode(&body)
}

async fn read_length<R>(from: &mut R) -> Result<u64, ProtoError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    let mut prefix = [0; uvarint::MAX_LEN];
    for end in 0..uvarint::MAX_LEN {
        let mut byte = [0];
        if from.read(&mut byte).await? == 0 {
            return Err(match end {
                0 => ProtoError::Closed,
                _ => ProtoError::Truncated,
            });
        }
        [prefix[end]] = byte;
        if let Some((value, _)) = uvarint::decode(&prefix[..=end])? {
            return Ok(value);
        }
    }
    Err(ProtoError::Malformed("uvarint overflow".into()))
}

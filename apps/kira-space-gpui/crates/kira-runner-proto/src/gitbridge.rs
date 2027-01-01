//! The private socket between the running app and `kira-runner gitbridge`, git's `ext::` helper
//! for a repository on a host: one JSON request line, one JSON reply line, then the pack bytes.

use std::io;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _};
use tokio::io::{AsyncWrite, AsyncWriteExt as _};

use crate::wire::is_zero;

/// The variable naming the app's socket, set on the git process that runs the helper.
pub const SOCKET_ENV: &str = "KIRA_GITBRIDGE_SOCK";
/// The variable holding the socket's token.
pub const TOKEN_ENV: &str = "KIRA_GITBRIDGE_TOKEN";

/// Bounds a request or reply line.
const MAX_LINE: u64 = 8 << 10;

/// What the helper asks for. It holds the token, so it has no `Debug`.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub token: String,
    pub host: String,
    pub service: String,
    pub repo: String,
    /// git's `GIT_PROTOCOL`, empty for protocol v0.
    #[serde(skip_serializing_if = "is_zero")]
    pub protocol: String,
}

/// The app's answer. Pack bytes follow an `ok` one.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub ok: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub error: String,
}

/// Writes `value` as one line.
pub async fn write_line<W, T>(to: &mut W, value: &T) -> io::Result<()>
where
    W: AsyncWrite + Unpin + ?Sized,
    T: Serialize,
{
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    to.write_all(&line).await
}

/// Reads one line and nothing past it: pack bytes may follow. The error never holds the line,
/// which may carry the token.
pub async fn read_line<R, T>(from: &mut R) -> io::Result<T>
where
    R: AsyncBufRead + Unpin + ?Sized,
    T: DeserializeOwned,
{
    let mut line = Vec::new();
    from.take(MAX_LINE).read_until(b'\n', &mut line).await?;
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "malformed gitbridge line");
    let body = line.strip_suffix(b"\n").ok_or_else(malformed)?;
    serde_json::from_slice(body).map_err(|_| malformed())
}

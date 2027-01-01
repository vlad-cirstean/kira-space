//! Posts hook events to a daemon's hook socket and keeps the ones it acknowledged.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper::header::{AUTHORIZATION, CONNECTION, HOST, HeaderValue};
use hyper::{Request, StatusCode};
use hyper_util::rt::TokioIo;
use kira_base::clock::deadline;
use kira_base::sync::lock;
use tokio::net::UnixStream;
use tokio::time::timeout_at;

/// The terminal id header, equal to the runner session id.
const TERMINAL_HEADER: &str = "x-kira-terminal";
const LIMIT: Duration = Duration::from_secs(20);

pub type Token = Pin<Box<dyn Future<Output = String> + Send>>;

/// Gives the bearer for a session's hooks; empty when it cannot, so the post is not acknowledged.
type TokenOf = Box<dyn Fn(String) -> Token + Send + Sync>;

pub struct Hooks {
    socket: PathBuf,
    token: TokenOf,
    acked: Mutex<HashMap<String, Vec<String>>>,
}

impl Hooks {
    pub fn new(socket: PathBuf, token: impl Fn(String) -> Token + Send + Sync + 'static) -> Self {
        Self {
            socket,
            token: Box::new(token),
            acked: Mutex::new(HashMap::new()),
        }
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// Posts one hook that asks no decision. A 200 means the daemon made it durable, so the body
    /// must reach the desktop exactly once: [`Hooks::acked`] keeps it.
    pub async fn post(&self, session: &str, body: &str) -> io::Result<()> {
        let status = timeout_at(deadline(LIMIT), self.send(session, body))
            .await
            .map_err(|_| io::Error::other("hook post timed out"))??;
        if status != StatusCode::OK {
            return Err(io::Error::other(format!("hook answered {status}")));
        }
        lock(&self.acked)
            .entry(session.to_owned())
            .or_default()
            .push(body.to_owned());
        Ok(())
    }

    async fn send(&self, session: &str, body: &str) -> io::Result<StatusCode> {
        let bearer = format!("Bearer {}", (self.token)(session.to_owned()).await);
        let mut bearer = HeaderValue::from_str(&bearer).map_err(io::Error::other)?;
        bearer.set_sensitive(true);
        let request = Request::post("/hook")
            .header(HOST, "runner")
            .header(CONNECTION, "close")
            .header(AUTHORIZATION, bearer)
            .header(TERMINAL_HEADER, session)
            .body(Full::new(Bytes::copy_from_slice(body.as_bytes())))
            .map_err(io::Error::other)?;
        let stream = UnixStream::connect(&self.socket).await?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(io::Error::other)?;
        // The response and its body are dropped here, which lets the connection end.
        let request = async move { sender.send_request(request).await.map(|r| r.status()) };
        let (status, connection) = tokio::join!(request, connection);
        let status = status.map_err(io::Error::other)?;
        // The status is in: how the connection ended after it says nothing about the post.
        connection.ok();
        Ok(status)
    }

    /// The bodies the daemon answered 200 for `session`, in post order.
    pub fn acked(&self, session: &str) -> Vec<String> {
        lock(&self.acked).get(session).cloned().unwrap_or_default()
    }
}

/// A hook body unique per session and index.
pub fn body(session: &str, index: usize) -> String {
    let session = serde_json::Value::from(session);
    format!(r#"{{"hook_event_name":"Notification","session_id":{session},"message":"n{index}"}}"#)
}

//! A private unix socket: a 0700 temp folder holding the socket `s` (macOS caps the path at 104
//! bytes) and a random token. A caller builds its server on top.

use std::future::Future;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt as _};
use hmac::{Hmac, Mac as _};
use kira_base::clock::deadline;
use sha2::Sha256;
use subtle::ConstantTimeEq as _;
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};
use tokio_util::sync::CancellationToken;

/// An empty or guessable token would match a missing bearer header.
const MIN_TOKEN_BYTES: usize = 16;
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);

/// The listener's secret. It has no `Debug`, and is never logged.
#[derive(Clone)]
pub struct Tokens(Arc<str>);

impl Tokens {
    /// A secret of `token_bytes` random bytes, for a server that binds its own socket.
    pub fn random(token_bytes: usize) -> io::Result<Self> {
        if token_bytes < MIN_TOKEN_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("localsock: TokenBytes {token_bytes} below minimum {MIN_TOKEN_BYTES}"),
            ));
        }
        let secret = kira_base::random::hex(token_bytes)
            .map_err(|error| context("token", &io::Error::other(error.to_string())))?;
        Ok(Self(secret.into()))
    }

    pub fn secret(&self) -> &str {
        &self.0
    }

    /// The per-launch bearer of `id`: an HMAC of `id` under the token. A launch's environment
    /// carries only this, so one agent's bearer proves its own id and no other.
    pub fn token_for(&self, id: &str) -> String {
        // HMAC takes a key of any length, so this cannot fail; an empty bearer matches nothing.
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(self.0.as_bytes()) else {
            return String::new();
        };
        mac.update(id.as_bytes());
        kira_base::digest::hex(&mac.finalize().into_bytes())
    }

    /// Whether `token` is `token_for(id)`, compared in constant time.
    pub fn valid_for(&self, id: &str, token: &str) -> bool {
        let want = self.token_for(id);
        !want.is_empty() && bool::from(want.as_bytes().ct_eq(token.as_bytes()))
    }
}

/// Owns the folder and the socket; both go with it.
pub struct Listener {
    // Before `dir`: the socket closes, then its folder is removed.
    socket: std::os::unix::net::UnixListener,
    dir: TempDir,
    path: PathBuf,
    tokens: Tokens,
}

impl Listener {
    /// A folder whose name starts with `prefix`, so a stray one is traceable to its caller, and a
    /// token of `token_bytes` random bytes.
    pub fn bind(prefix: &str, token_bytes: usize) -> io::Result<Self> {
        // Refused before anything is made.
        let tokens = Tokens::random(token_bytes)?;
        // Each failure below drops `dir`, which removes the folder.
        let dir = tempfile::Builder::new()
            .prefix(prefix)
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .map_err(|error| context("mkdtemp", &error))?;
        let path = dir.path().join("s");
        let socket = std::os::unix::net::UnixListener::bind(&path)
            .map_err(|error| context("listen", &error))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| context("chmod socket", &error))?;
        Ok(Self {
            socket,
            dir,
            path,
            tokens,
        })
    }

    /// The folder: callers write a shim script or other files beside the socket in it.
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    /// Accepts until `stop`, and drives one `handler` future per connection; a handler gets the
    /// token and may end early on it. On stop the socket closes, running handlers are awaited and
    /// the folder is removed. Handlers share this one future: blocking work goes elsewhere.
    pub async fn serve<F: Future<Output = ()>>(
        self,
        stop: CancellationToken,
        mut handler: impl FnMut(UnixStream, CancellationToken) -> F,
    ) -> io::Result<()> {
        let Self { socket, dir, .. } = self;
        socket.set_nonblocking(true)?;
        let listener = UnixListener::from_std(socket)?;
        serve_unix(listener, stop.clone(), |stream| {
            handler(stream, stop.clone())
        })
        .await;
        dir.close()
    }
}

/// A listener [`serve_listener`] can take.
pub trait Accept: Send + Sync + 'static {
    type Stream: Send;

    fn next(&self) -> impl Future<Output = io::Result<Self::Stream>> + Send;
}

impl Accept for UnixListener {
    type Stream = UnixStream;

    async fn next(&self) -> io::Result<UnixStream> {
        self.accept().await.map(|(stream, _)| stream)
    }
}

impl Accept for TcpListener {
    type Stream = TcpStream;

    async fn next(&self) -> io::Result<TcpStream> {
        self.accept().await.map(|(stream, _)| stream)
    }
}

/// [`serve_connections`] on a listener, which `stop` closes.
pub async fn serve_listener<L: Accept, F>(
    listener: L,
    stop: CancellationToken,
    handler: impl FnMut(L::Stream) -> F,
) where
    F: Future<Output = ()>,
{
    let listener = Arc::new(listener);
    let accept = move || {
        let listener = Arc::clone(&listener);
        async move { listener.next().await }
    };
    serve_connections(accept, stop, handler).await;
}

/// [`serve_listener`] on a Unix listener.
pub async fn serve_unix<F>(
    listener: UnixListener,
    stop: CancellationToken,
    handler: impl FnMut(UnixStream) -> F,
) where
    F: Future<Output = ()>,
{
    serve_listener(listener, stop, handler).await;
}

/// The accept loop of a server that binds its own listener: drives one `handler` future per
/// connection until `stop`, then drops `accept`, so a listener it owns refuses new calls, and
/// awaits the running ones. A failing accept is logged once and
/// retried after a pause. Handlers share this one future: blocking work goes elsewhere.
pub async fn serve_connections<S, A, F>(
    mut accept: impl FnMut() -> A,
    stop: CancellationToken,
    mut handler: impl FnMut(S) -> F,
) where
    A: Future<Output = io::Result<S>>,
    F: Future<Output = ()>,
{
    let mut running = FuturesUnordered::new();
    let mut failing = false;
    let mut paused = None;
    loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => break,
            Some(()) = running.next(), if !running.is_empty() => {}
            () = async {
                match paused {
                    Some(until) => tokio::time::sleep_until(until).await,
                    None => std::future::pending().await,
                }
            }, if paused.is_some() => paused = None,
            accepted = accept(), if paused.is_none() => match accepted {
                Ok(stream) => {
                    failing = false;
                    running.push(handler(stream));
                }
                Err(error) => {
                    if !failing {
                        tracing::warn!(scope = "localsock", err = %error, "accept failed");
                    }
                    failing = true;
                    paused = Some(deadline(ACCEPT_PAUSE));
                }
            }
        }
    }
    drop(accept);
    while running.next().await.is_some() {}
}

fn context(what: &str, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("localsock: {what}: {error}"))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::io::AsyncReadExt as _;

    use super::*;

    #[tokio::test]
    async fn stop_waits_for_accepted_connections() {
        for _ in 0..50 {
            let listener = Listener::bind("kira-ls-", 16).expect("bind");
            let path = listener.path().to_path_buf();
            let dir = listener.dir().to_path_buf();
            let stop = CancellationToken::new();
            let running = AtomicU32::new(0);
            let serving = listener.serve(stop.clone(), |mut stream, _| {
                running.fetch_add(1, Ordering::SeqCst);
                let running = &running;
                async move {
                    // Ends at the client's close.
                    stream.read_to_end(&mut Vec::new()).await.ok();
                    running.fetch_sub(1, Ordering::SeqCst);
                }
            });
            let dialing = async {
                for _ in 0..20 {
                    if UnixStream::connect(&path).await.is_err() {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
                stop.cancel();
            };
            let (served, ()) = tokio::join!(serving, dialing);
            served.expect("serve");
            assert_eq!(running.load(Ordering::SeqCst), 0);
            assert!(!dir.exists());
        }
    }
}

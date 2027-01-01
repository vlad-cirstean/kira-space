//! The listener of one provider and the provider's generated files.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::body::Body;
use hyper::{Request, Response, StatusCode};
use kira_backend::guard_future;
use kira_files::{Perm, Service, WriteOptions};
use kira_local_http::reply::{json, status};
use kira_local_http::{hook, serve};
use kira_process::socket::{Listener, Tokens};
use kira_svc_agents::error::AgentError;
use kira_svc_agents::hooks::{HookFile, HookHost, HookPaths};
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::delivery::{Delivery, Refused};

/// How long the requests in flight may take once the hub closes.
const CLOSE_GRACE: Duration = Duration::from_secs(5);
const TOKEN_BYTES: usize = 32;

/// Writes `file` into `dir` with its exact mode, creating the folders between.
pub(crate) fn write(dir: &Path, file: &HookFile) -> Result<(), AgentError> {
    let options = WriteOptions {
        mode: Some(file.mode),
        perm: Perm::Static,
        ..WriteOptions::default()
    };
    Service::host_private()
        .write(&dir.join(&file.name), &file.data, &options)
        .map(drop)
        .map_err(|error| AgentError::failed(format!("agent hooks: write {}: {error}", file.name)))
}

/// What a launch needs of one provider's endpoint.
pub(crate) struct Endpoint {
    pub(crate) paths: HookPaths,
    pub(crate) tokens: Tokens,
}

/// Binds the socket of `provider` and writes its files: under `stable` when running agents keep
/// reading them, else beside the socket.
pub(crate) fn open(
    provider: &str,
    host: &dyn HookHost,
    stable: Option<&Path>,
    curl: Option<PathBuf>,
) -> Result<(Endpoint, Listener), AgentError> {
    // The folder is private, so no other user reaches the socket or reads the files.
    let listener = Listener::bind("kira-agent-", TOKEN_BYTES)
        .map_err(|error| AgentError::failed(format!("agent hooks: {error}")))?;
    let dir = match stable {
        Some(stable) if host.outlives_app() => stable.join(provider),
        _ => listener.dir().to_path_buf(),
    };
    let paths = HookPaths {
        dir,
        socket: listener.path().to_path_buf(),
        curl,
    };
    for file in host.files(&paths)? {
        write(&paths.dir, &file)?;
    }
    let endpoint = Endpoint {
        paths,
        tokens: listener.tokens().clone(),
    };
    Ok((endpoint, listener))
}

/// What the requests of one socket are answered with.
pub(crate) struct Server {
    pub(crate) provider: &'static str,
    pub(crate) body_limit: usize,
    pub(crate) tokens: Tokens,
    pub(crate) delivery: Arc<Delivery>,
}

impl Server {
    /// Serves until `stop`, then lets the requests in flight end before it cuts the connections.
    pub(crate) async fn serve(self, listener: Listener, stop: CancellationToken) {
        let cut = CancellationToken::new();
        let busy = TaskTracker::new();
        let accept = listener.serve(stop.clone(), |stream, _| {
            let connection = self.connection(stream, cut.clone(), busy.clone());
            async {
                // One request's panic must not end the endpoint.
                if guard_future("agent hook connection", connection)
                    .await
                    .is_err()
                {
                    tracing::error!(scope = "ade", "agent hooks: request panic");
                }
            }
        });
        let grace = async {
            stop.cancelled().await;
            busy.close();
            tokio::time::timeout(CLOSE_GRACE, busy.wait()).await.ok();
            cut.cancel();
        };
        let (served, ()) = tokio::join!(accept, grace);
        if let Err(error) = served {
            tracing::warn!(scope = "ade", provider = self.provider, err = %error, "agent hooks: listener");
        }
    }

    async fn connection(&self, stream: UnixStream, cut: CancellationToken, busy: TaskTracker) {
        let answer = |request| {
            // Held until the reply is written, so the close waits for it.
            let held = busy.token();
            async move {
                let reply = self.answer(request).await;
                reply.map(|body| {
                    body.map_frame(move |frame| {
                        let _ = &held;
                        frame
                    })
                })
            }
        };
        serve::serve("agent hooks", stream, &cut, serve::HEADER_LIMIT, answer).await;
    }

    async fn answer<B>(&self, request: Request<B>) -> Response<Full<Bytes>>
    where
        B: Body,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let admitted = match hook::admit(&request, &self.tokens, "/hook") {
            Ok(admitted) => admitted,
            Err(refused) => return status(refused),
        };
        let body = match hook::read_body(request.into_body(), self.body_limit).await {
            Ok(body) => body,
            Err(refused) => return status(refused),
        };
        let terminal = admitted.terminal.as_str();
        match self.delivery.take(terminal, self.provider, &body).await {
            Ok(Some(reply)) => json(reply.into()),
            Ok(None) => status(StatusCode::OK),
            Err(Refused::Decode(error)) => {
                tracing::warn!(scope = "ade", terminal, provider = self.provider, err = %error.message, "agent hooks: refused");
                status(StatusCode::BAD_REQUEST)
            }
            Err(Refused::UnknownProvider) => status(StatusCode::NOT_FOUND),
            Err(Refused::Stopped) => status(StatusCode::SERVICE_UNAVAILABLE),
        }
    }
}

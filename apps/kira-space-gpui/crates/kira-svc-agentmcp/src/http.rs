//! The loopback listener and the MCP service behind it. The bearer token is checked and removed
//! here: the service keeps a request's head and logs messages, so it never sees the token.

use std::convert::Infallible;
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::BodyExt as _;
use http_body_util::combinators::BoxBody;
use hyper::body::Body;
use hyper::header::{AUTHORIZATION, ORIGIN};
use hyper::{Request, Response, StatusCode};
use kira_local_http::bearer::Bearer;
use kira_local_http::reply::status;
use kira_local_http::serve;
use kira_process::socket::serve_listener;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::grants::Core;
use crate::handler::Handler;

/// The MCP endpoint's path.
pub const PATH: &str = "/mcp";
/// Caps one request body: tool calls send kilobytes.
pub const MAX_REQUEST_BYTES: usize = 8 << 20;
/// The head timer also runs between the requests of a connection.
const IDLE_LIMIT: Duration = Duration::from_secs(120);
/// How long the requests in flight may take once the server closes.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

type Service = StreamableHttpService<Handler, NeverSessionManager>;
type Reply = Response<BoxBody<Bytes, Infallible>>;

/// Serves the listener the first grant sends, until `stop`.
pub(crate) async fn serve(
    started: oneshot::Receiver<TcpListener>,
    core: Arc<Core>,
    stop: CancellationToken,
) {
    let listener = tokio::select! {
        () = stop.cancelled() => return,
        started = started => match started {
            Ok(listener) => listener,
            Err(_) => return,
        },
    };
    let listener = match tokio::net::TcpListener::from_std(listener) {
        Ok(listener) => listener,
        Err(error) => {
            tracing::warn!(scope = "ade", err = %error, "agentmcp: listener");
            return;
        }
    };
    let cut = CancellationToken::new();
    let busy = TaskTracker::new();
    let service = service(Arc::clone(&core), cut.clone());
    let accept = serve_listener(listener, stop.clone(), |stream| {
        let (core, service, cut, busy) = (&core, &service, cut.clone(), busy.clone());
        async move {
            let answer = |request| {
                // Held until the reply is written, so the close waits for it.
                let held = busy.token();
                async move {
                    answer(core, service, request).await.map(|body| {
                        body.map_frame(move |frame| {
                            let _ = &held;
                            frame
                        })
                    })
                }
            };
            serve::serve("agent server", stream, &cut, IDLE_LIMIT, answer).await;
        }
    });
    let grace = async {
        stop.cancelled().await;
        busy.close();
        tokio::time::timeout(CLOSE_GRACE, busy.wait()).await.ok();
        cut.cancel();
    };
    tokio::join!(accept, grace);
}

/// No session is kept, an answer is one JSON body unless the call reports progress, and only
/// loopback names are served. `stop` ends the calls in flight.
fn service(core: Arc<Core>, stop: CancellationToken) -> Service {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(MAX_REQUEST_BYTES)
        .with_cancellation_token(stop)
        .enforce_origin_validation();
    StreamableHttpService::new(
        move || Ok(Handler(Arc::clone(&core))),
        Arc::new(NeverSessionManager::default()),
        config,
    )
}

/// Path, origin, bearer, in that order; then the protocol.
async fn answer<B>(core: &Core, service: &Service, mut request: Request<B>) -> Reply
where
    B: Body + Send + 'static,
    B::Error: std::fmt::Display,
{
    if request.uri().path() != PATH {
        return status(StatusCode::NOT_FOUND).map(http_body_util::BodyExt::boxed);
    }
    // No browser tab may reach the server.
    if request.headers().contains_key(ORIGIN) {
        return status(StatusCode::FORBIDDEN).map(http_body_util::BodyExt::boxed);
    }
    let caller =
        Bearer::of(request.headers()).and_then(|bearer| core.grants.admit(bearer.expose()));
    let Some(caller) = caller else {
        return status(StatusCode::UNAUTHORIZED).map(http_body_util::BodyExt::boxed);
    };
    request.headers_mut().remove(AUTHORIZATION);
    request.extensions_mut().insert(caller);
    service.handle(request).await
}

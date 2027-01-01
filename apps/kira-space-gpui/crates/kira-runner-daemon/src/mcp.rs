//! Three loopback listeners that forward each HTTP request to the desktop's matching MCP server
//! over a stream of the desktop link. No desktop means 503: tools fail closed. Neither header nor
//! body is read or logged.

use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::join_all;
use http_body_util::{Either, Full};
use hyper::body::{Body, Frame, Incoming, SizeHint};
use hyper::header::{CONNECTION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode, Uri};
use hyper_util::rt::{TokioIo, TokioTimer};
use kira_files::{Perm, Service, WriteOptions};
use kira_process::socket::serve_connections;
use kira_runner_proto::message::{MCP_AGENT, MCP_DB, MCP_SCRIPT, McpDial, Message};
use kira_runner_proto::mux::Stream;
use kira_runner_proto::{read_frame, write_frame};
use serde::{Deserialize, Serialize};
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::desk::Desk;
use crate::runtime::Spawner;

/// Keeps the ports over a restart; unlike `state.json` it outlives the daemon, so MCP configs
/// written into the host stay valid.
const FILE: &str = "mcpports.json";
/// Bounds the desktop's `McpReady`.
const DIAL_TIMEOUT: Duration = Duration::from_secs(10);
const HEADER_LIMIT: Duration = Duration::from_secs(10);
/// The body of the 503 a call gets while no desktop is linked.
const OFFLINE_BODY: &[u8] = br#"{"error":"Kira desktop offline"}"#;
/// Headers of one hop, and what a proxy in front of this one would claim.
const HOP: [&str; 12] = [
    "connection",
    "proxy-connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
];

/// The ports of the three listeners.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ports {
    pub agent: i64,
    pub db: i64,
    pub script: i64,
}

/// The listeners, bound and not yet served.
pub struct Proxy {
    listeners: [(&'static str, TcpListener); 3],
    ports: Ports,
}

/// On the port of the last run when it is free, else on a fresh one.
fn listen(port: i64) -> io::Result<TcpListener> {
    let bind = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    let listener = match u16::try_from(port) {
        Ok(port @ 1..) => bind(port).or_else(|_| bind(0))?,
        _ => bind(0)?,
    };
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn port_of(listener: &TcpListener) -> io::Result<i64> {
    Ok(listener.local_addr()?.port().into())
}

impl Proxy {
    /// Binds every listener and records the ports. Blocks.
    pub fn bind(state: &Path) -> io::Result<Self> {
        let file = state.join(FILE);
        // A file that does not read costs only the old ports.
        let last: Ports = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let listeners = [
            (MCP_AGENT, listen(last.agent)?),
            (MCP_DB, listen(last.db)?),
            (MCP_SCRIPT, listen(last.script)?),
        ];
        let ports = Ports {
            agent: port_of(&listeners[0].1)?,
            db: port_of(&listeners[1].1)?,
            script: port_of(&listeners[2].1)?,
        };
        let options = WriteOptions {
            mode: Some(0o600),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        Service::host_private()
            .write(&file, &serde_json::to_vec(&ports)?, &options)
            .map_err(io::Error::other)?;
        Ok(Self { listeners, ports })
    }

    pub fn ports(&self) -> Ports {
        self.ports
    }

    /// Serves all listeners until the spawner stops, which also cuts the open connections.
    pub async fn serve(self, desk: Desk, spawner: Spawner) {
        let served = self.listeners.map(|(which, listener)| {
            let (desk, spawner) = (desk.clone(), spawner.clone());
            async move {
                let listener = match tokio::net::TcpListener::from_std(listener) {
                    Ok(listener) => Arc::new(listener),
                    Err(error) => {
                        tracing::error!(which, error = %error.kind(), "mcp proxy not served");
                        return;
                    }
                };
                let accept = move || {
                    let listener = Arc::clone(&listener);
                    async move { listener.accept().await.map(|(stream, _)| stream) }
                };
                let stop = spawner.token().clone();
                serve_connections(accept, stop.clone(), |stream| {
                    let (desk, spawner, stop) = (desk.clone(), spawner.clone(), stop.clone());
                    async move {
                        let service = service_fn(move |request| {
                            let (desk, spawner) = (desk.clone(), spawner.clone());
                            async move {
                                let response = forward(which, request, &desk, &spawner).await;
                                Ok::<_, Infallible>(response.unwrap_or_else(offline))
                            }
                        });
                        let connection = http1::Builder::new()
                            .timer(TokioTimer::new())
                            .header_read_timeout(HEADER_LIMIT)
                            .serve_connection(TokioIo::new(stream), service);
                        tokio::select! {
                            () = stop.cancelled() => {}
                            served = connection => {
                                if served.is_err() {
                                    tracing::debug!(which, "mcp connection broke");
                                }
                            }
                        }
                    }
                })
                .await;
            }
        });
        join_all(served).await;
    }
}

/// The desktop's answer, whose body keeps the stream to it open.
struct Upstream {
    body: Incoming,
    _connection: DropGuard,
}

impl Body for Upstream {
    type Data = Bytes;
    type Error = hyper::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, hyper::Error>>> {
        Pin::new(&mut self.body).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

type Answer = Response<Either<Upstream, Full<Bytes>>>;

/// The desktop did not take the call.
struct Offline;

fn offline(_: Offline) -> Answer {
    let mut response = Response::new(Either::Right(Full::new(Bytes::from_static(OFFLINE_BODY))));
    *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

/// A stream to the desktop's server `which`.
async fn dial(which: &str, desk: &Desk) -> Result<Stream, Offline> {
    let mut stream = desk.open().map_err(|_| Offline)?;
    let ask = McpDial {
        which: which.to_owned(),
        ..McpDial::default()
    };
    let ready = async {
        write_frame(&mut stream, &ask.into()).await?;
        read_frame(&mut stream).await
    };
    match tokio::time::timeout(DIAL_TIMEOUT, ready).await {
        Ok(Ok(Message::McpReady(_))) => Ok(stream),
        _ => Err(Offline),
    }
}

fn strip_hop(headers: &mut HeaderMap) {
    let named: Vec<HeaderName> = headers
        .get_all(CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|name| name.trim().parse().ok())
        .collect();
    for name in named {
        headers.remove(name);
    }
    for name in HOP {
        headers.remove(name);
    }
    headers.remove("x-forwarded-proto");
}

/// One request on a stream of its own: a desktop that restarted takes its streams with it, and a
/// request on a reused dead one would surface as an offline answer.
async fn forward(
    which: &str,
    mut request: Request<Incoming>,
    desk: &Desk,
    spawner: &Spawner,
) -> Result<Answer, Offline> {
    let stream = dial(which, desk).await?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|_| Offline)?;
    // Cancelled when the answer, or the wait for it, is dropped.
    let cut = spawner.token().child_token();
    let guard = cut.clone().drop_guard();
    spawner.spawn(drive(connection, cut));

    let path = request.uri().path_and_query().cloned();
    *request.uri_mut() = match path {
        Some(path) => Uri::from(path),
        None => Uri::from_static("/"),
    };
    strip_hop(request.headers_mut());
    request
        .headers_mut()
        .insert(CONNECTION, HeaderValue::from_static("close"));
    let mut response = sender.send_request(request).await.map_err(|_| Offline)?;
    strip_hop(response.headers_mut());
    Ok(response.map(|body| {
        Either::Left(Upstream {
            body,
            _connection: guard,
        })
    }))
}

async fn drive(connection: impl Future<Output = hyper::Result<()>> + Send, cut: CancellationToken) {
    tokio::select! {
        () = cut.cancelled() => {}
        // How it ended shows in the answer.
        ended = connection => drop(ended),
    }
}

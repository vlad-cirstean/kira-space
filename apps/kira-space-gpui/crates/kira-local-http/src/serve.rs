//! One HTTP/1 connection.

use std::convert::Infallible;
use std::time::Duration;

use hyper::body::{Body, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

/// How long a request head may take. The timer also runs between the requests of a connection.
pub const HEADER_LIMIT: Duration = Duration::from_secs(10);

/// Answers the requests of `stream` until the peer leaves or `stop`, which cuts the connection.
/// An upgraded connection leaves here: whoever took it cuts it. `server` names it in the log.
pub async fn serve<S, F, B>(
    server: &str,
    stream: S,
    stop: &CancellationToken,
    header_limit: Duration,
    answer: impl Fn(Request<Incoming>) -> F,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    F: Future<Output = Response<B>>,
    B: Body + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let service = service_fn(|request| {
        let response = answer(request);
        async move { Ok::<_, Infallible>(response.await) }
    });
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(header_limit)
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    tokio::select! {
        () = stop.cancelled() => {}
        served = connection => {
            if served.is_err() {
                tracing::debug!(server, "connection broke");
            }
        }
    }
}

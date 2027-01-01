//! One HTTP/1 connection, and a close that lets the requests in flight end.

use std::convert::Infallible;
use std::time::Duration;

use http_body_util::BodyExt as _;
use http_body_util::combinators::MapFrame;
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// How long a request head may take. The timer also runs between the requests of a connection.
pub const HEADER_LIMIT: Duration = Duration::from_secs(10);

/// What one connection allows its peer. A [`Duration`] is the head limit of the usual case: the
/// answer is dropped once the peer leaves.
#[derive(Clone, Copy)]
pub struct Limits {
    head: Duration,
    to_end: bool,
}

impl Limits {
    /// For an endpoint whose work must not be lost: an answer runs to its end after the peer
    /// stopped waiting for it, and only a stop cuts it.
    pub fn to_end(head: Duration) -> Self {
        Self { head, to_end: true }
    }
}

impl From<Duration> for Limits {
    fn from(head: Duration) -> Self {
        Self {
            head,
            to_end: false,
        }
    }
}

/// How long the requests in flight may take once a server closes.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

/// Answers the requests of `stream` until the peer leaves or `stop`, which cuts the connection.
/// An upgraded connection leaves here: whoever took it cuts it. `server` names it in the log.
pub async fn serve<S, F, B>(
    server: &str,
    stream: S,
    stop: &CancellationToken,
    limits: impl Into<Limits>,
    answer: impl Fn(Request<Incoming>) -> F,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    F: Future<Output = Response<B>>,
    B: Body + 'static,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let limits = limits.into();
    let service = service_fn(|request| {
        let response = answer(request);
        async move { Ok::<_, Infallible>(response.await) }
    });
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(limits.head)
        // Without it, hyper reads for the peer's end while it answers and drops the answer.
        .half_close(limits.to_end)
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

/// Passes a reply's frames on; dropped with the body.
type Holding<D> = Box<dyn FnMut(Frame<D>) -> Frame<D> + Send>;

/// A reply whose request counts as in flight until the body is dropped.
pub type Held<B> = MapFrame<B, Holding<<B as Body>::Data>>;

/// The connections of one server, cut only after the requests in flight ended or the grace
/// passed.
#[derive(Default)]
pub struct Drain {
    cut: CancellationToken,
    busy: TaskTracker,
}

impl Drain {
    /// Cancelled when the connections are cut.
    pub fn cut(&self) -> &CancellationToken {
        &self.cut
    }

    /// Counts a request as in flight from this call until its reply is written.
    pub fn held<B, F>(&self, reply: F) -> impl Future<Output = Response<Held<B>>> + use<B, F>
    where
        B: Body,
        B::Data: 'static,
        F: Future<Output = Response<B>>,
    {
        let held = self.busy.token();
        async move {
            reply.await.map(|body| {
                let keep: Holding<B::Data> = Box::new(move |frame| {
                    let _ = &held;
                    frame
                });
                body.map_frame(keep)
            })
        }
    }

    /// Waits for `stop`, then for the requests in flight, then cuts the connections. Run it
    /// beside the accept loop.
    pub async fn close(&self, stop: &CancellationToken) {
        stop.cancelled().await;
        self.busy.close();
        tokio::time::timeout(CLOSE_GRACE, self.busy.wait())
            .await
            .ok();
        self.cut.cancel();
    }
}

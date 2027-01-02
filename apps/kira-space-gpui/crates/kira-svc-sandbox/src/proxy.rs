//! The loopback `CONNECT` proxy a run with a closed network reaches its allowed hosts through:
//! port 443 of an allowed host only, one token per run, every refusal counted for its run.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::header::{CONTENT_TYPE, HeaderMap, HeaderValue, PROXY_AUTHORIZATION};
use hyper::upgrade::OnUpgrade;
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioIo;
use kira_base::sync::lock;
use kira_base::{random, token};
use kira_local_http::reply::status;
use kira_local_http::serve::{HEADER_LIMIT, serve};
use kira_process::socket::serve_listener;
use kira_proxy::Kind;
use kira_runner_proto::relay;
use kira_svc_agents::lookup::Environ;
use tokio::net::TcpStream;
use tokio_util::sync::CancellationToken;
use tower_service::Service as _;

use crate::denials::{Denial, Hub};

/// The hosts one run may reach.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostAllowlist {
    pub exact: Vec<String>,
    /// Domain suffixes; each also matches its subdomains.
    pub suffixes: Vec<String>,
}

impl HostAllowlist {
    pub fn allows(&self, host: &str) -> bool {
        let host = host.to_lowercase();
        self.exact.contains(&host)
            || self.suffixes.iter().any(|suffix| {
                host.strip_suffix(suffix)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            })
    }
}

/// The far end of a tunnel.
pub use kira_proxy::Stream as Upstream;

/// How the proxy reaches a host it admitted.
pub trait Dial: Send + Sync {
    fn dial<'a>(&'a self, host: &'a str, port: u16)
    -> BoxFuture<'a, io::Result<Box<dyn Upstream>>>;
}

/// The limit of one connection, name lookup and proxy handshake included.
const DIAL_TIMEOUT: Duration = Duration::from_secs(15);

/// A direct connection.
pub struct Direct;

impl Dial for Direct {
    fn dial<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> BoxFuture<'a, io::Result<Box<dyn Upstream>>> {
        Box::pin(async move {
            // It starts the other address family after 300 ms, so one family that drops packets
            // does not hold up the tunnel.
            let mut connector = HttpConnector::new();
            connector.enforce_http(false);
            // Shared out between the addresses of a family, so a silent one is left behind.
            connector.set_connect_timeout(Some(DIAL_TIMEOUT));
            let target =
                Uri::try_from(format!("http://{host}:{port}")).map_err(io::Error::other)?;
            std::future::poll_fn(|cx| connector.poll_ready(cx))
                .await
                .map_err(io::Error::other)?;
            let stream = tokio::time::timeout(DIAL_TIMEOUT, connector.call(target))
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
                .map_err(io::Error::other)?;
            Ok(Box::new(stream.into_inner()) as Box<dyn Upstream>)
        })
    }
}

/// Through the user's own proxy when their environment names one for the host, else [`Direct`].
pub struct UserRoute {
    environ: Environ,
}

impl UserRoute {
    pub fn new(environ: Environ) -> Self {
        Self { environ }
    }

    fn proxy_for(&self, authority: &str) -> io::Result<Option<kira_proxy::Proxy>> {
        let environ = (self.environ)();
        let var = |name: &str| {
            kira_process::env_value(&environ, name)
                .and_then(|value| value.to_str())
                .map(str::to_owned)
        };
        kira_proxy::lookup(&var, true, authority)
    }
}

impl Dial for UserRoute {
    fn dial<'a>(
        &'a self,
        host: &'a str,
        port: u16,
    ) -> BoxFuture<'a, io::Result<Box<dyn Upstream>>> {
        Box::pin(async move {
            let authority = format!("{host}:{port}");
            let Some(proxy) = self.proxy_for(&authority)? else {
                return Direct.dial(host, port).await;
            };
            let through = async {
                match proxy.kind {
                    Kind::Socks5 => kira_proxy::socks(&proxy, "https", &authority).await,
                    Kind::Http => kira_proxy::tunnel(&proxy, None, &authority).await,
                    Kind::Https => {
                        let tls = kira_proxy::system_tls()?;
                        kira_proxy::tunnel(&proxy, Some(tls), &authority).await
                    }
                }
            };
            tokio::time::timeout(DIAL_TIMEOUT, through)
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
        })
    }
}

/// A run's own proxy address; its token says which run a request is. No `Debug`: it is a secret.
#[derive(Clone)]
pub struct ProxyUrl(String);

impl ProxyUrl {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

struct Run {
    id: String,
    token: token::Stored,
    allow: Arc<HostAllowlist>,
}

pub struct Proxy {
    address: SocketAddr,
    runs: Mutex<Vec<Run>>,
    hub: Arc<Hub>,
    dial: Arc<dyn Dial>,
}

const USER: &str = "kira";
const TLS_PORT: &str = "443";
const REFUSAL: &str = "blocked by the Kira sandbox";

type Tunnel = Mutex<Option<(OnUpgrade, Box<dyn Upstream>)>>;

impl Proxy {
    /// Listens on a loopback port. The second value serves it until `stop`, which also cuts the
    /// open tunnels; it has to be driven on the runtime.
    pub fn start(
        hub: Arc<Hub>,
        dial: Arc<dyn Dial>,
        stop: CancellationToken,
    ) -> io::Result<(Arc<Self>, impl Future<Output = ()> + Send + 'static)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let proxy = Arc::new(Self {
            address: listener.local_addr()?,
            runs: Mutex::default(),
            hub,
            dial,
        });
        let serving = Arc::clone(&proxy).serve(listener, stop);
        Ok((proxy, serving))
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// A proxy address for the run, with its own token.
    pub fn register(&self, run_id: &str, allow: HostAllowlist) -> Result<ProxyUrl, random::Error> {
        let (secret, stored) = token::mint()?;
        lock(&self.runs).push(Run {
            id: run_id.to_owned(),
            token: stored,
            allow: Arc::new(allow),
        });
        Ok(ProxyUrl(format!(
            "http://{USER}:{}@{}",
            secret.reveal(),
            self.address
        )))
    }

    /// The run's tokens open nothing from now on.
    pub fn release(&self, run_id: &str) {
        lock(&self.runs).retain(|run| run.id != run_id);
    }

    /// How many tokens open something.
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        lock(&self.runs).len()
    }

    async fn serve(self: Arc<Self>, listener: TcpListener, stop: CancellationToken) {
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(scope = "agentsandbox", err = %error, "sandbox: proxy not served");
                return;
            }
        };
        serve_listener(listener, stop.clone(), |stream| {
            Arc::clone(&self).connection(stream, stop.clone())
        })
        .await;
    }

    async fn connection(self: Arc<Self>, stream: TcpStream, stop: CancellationToken) {
        let tunnel = Tunnel::default();
        serve("sandbox-proxy", stream, &stop, HEADER_LIMIT, |request| {
            self.answer(request, &tunnel)
        })
        .await;
        let Some((upgrade, mut upstream)) = lock(&tunnel).take() else {
            return;
        };
        let client = tokio::select! {
            () = stop.cancelled() => return,
            client = upgrade => client,
        };
        let Ok(client) = client else {
            return;
        };
        let mut client = TokioIo::new(client);
        // The run's own error when a side breaks off; nothing here can act on it.
        relay(&mut client, &mut upstream, Duration::ZERO, &stop)
            .await
            .ok();
    }

    async fn answer(
        &self,
        mut request: Request<Incoming>,
        tunnel: &Tunnel,
    ) -> Response<Full<Bytes>> {
        let authority = request
            .uri()
            .authority()
            .map_or_else(String::new, |authority| authority.as_str().to_owned());
        let Some((run_id, allow)) = self.run_for(request.headers()) else {
            return refusal();
        };
        // Userinfo is no part of a host, and would put a password into the run's refusals.
        let target = authority
            .rsplit_once('@')
            .map_or(authority.as_str(), |(_, host)| host);
        if request.method() != Method::CONNECT {
            // Plain HTTP carries no `CONNECT`, so the allowlist never sees it: refuse it all.
            if !target.is_empty() {
                self.refused(&run_id, target);
            }
            return refusal();
        }
        let host = match split_host_port(&authority) {
            Some((host, TLS_PORT)) if !authority.contains('@') && allow.allows(host) => {
                host.to_lowercase()
            }
            _ => {
                self.refused(&run_id, target);
                return refusal();
            }
        };
        match self.dial.dial(&host, 443).await {
            Ok(upstream) => {
                *lock(tunnel) = Some((hyper::upgrade::on(&mut request), upstream));
                status(StatusCode::OK)
            }
            Err(error) => {
                tracing::debug!(scope = "agentsandbox", err = %error.kind(), "sandbox: dial failed");
                status(StatusCode::BAD_GATEWAY)
            }
        }
    }

    fn refused(&self, run_id: &str, target: &str) {
        self.hub
            .emit(run_id, Denial::new("network", target, "proxy"));
    }

    /// The run whose token the request holds. Every token is compared, so the time taken does not
    /// say which matched.
    fn run_for(&self, headers: &HeaderMap) -> Option<(String, Arc<HostAllowlist>)> {
        let header = headers.get(PROXY_AUTHORIZATION)?.to_str().ok()?;
        let decoded = STANDARD.decode(header.strip_prefix("Basic ")?).ok()?;
        let decoded = String::from_utf8(decoded).ok()?;
        let (_, presented) = decoded.split_once(':')?;
        let mut found = None;
        for run in lock(&self.runs).iter() {
            if run.token.verify(presented) {
                found = Some((run.id.clone(), Arc::clone(&run.allow)));
            }
        }
        found
    }
}

fn refusal() -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::from_static(REFUSAL.as_bytes())));
    *response.status_mut() = StatusCode::FORBIDDEN;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    response
}

/// `host:port` or `[v6]:port`; `None` for anything else.
fn split_host_port(authority: &str) -> Option<(&str, &str)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, port) = rest.split_once("]:")?;
        return (!port.contains([':', '[', ']']) && !host.contains('[')).then_some((host, port));
    }
    let (host, port) = authority.rsplit_once(':')?;
    (!host.contains([':', '[', ']']) && !port.contains(['[', ']'])).then_some((host, port))
}

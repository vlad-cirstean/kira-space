//! Opens one connection to the engine, for `hyper`'s client.

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use hyper::Uri;
use hyper_util::client::legacy::connect::proxy::{SocksV5, Tunnel};
use hyper_util::client::legacy::connect::{Connected, Connection};
use hyper_util::rt::TokioIo;
use kira_runner_proto::transport::{ProcessLink, Transport as _};
use kira_service::Ctx;
use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpStream, UnixStream};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_util::sync::CancellationToken;
use tower_service::Service;

use super::endpoint::Target;
use super::proxy::{Kind, Proxy, host_of};

const DIAL_TIMEOUT: Duration = Duration::from_secs(15);

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub(crate) struct Io {
    stream: Box<dyn Stream>,
    /// Requests over it name the whole target, as a plain proxy needs.
    proxied: bool,
}

impl Connection for Io {
    fn connected(&self) -> Connected {
        Connected::new().proxy(self.proxied)
    }
}

kira_process::forward_io!(Io, stream);

#[derive(Clone)]
pub(crate) struct Connector {
    pub(crate) ctx: Ctx,
    pub(crate) target: Arc<Target>,
    pub(crate) tls: Option<Arc<ClientConfig>>,
    pub(crate) proxy: Option<Proxy>,
    /// For the connection to an HTTPS proxy.
    pub(crate) proxy_tls: Option<Arc<ClientConfig>>,
}

fn timed_out() -> io::Error {
    io::ErrorKind::TimedOut.into()
}

impl Connector {
    async fn open(self) -> io::Result<Io> {
        let mut proxied = false;
        let stream: Box<dyn Stream> = match &*self.target {
            Target::Unix(path) => Box::new(UnixStream::connect(path).await?),
            Target::Npipe => return Err(io::Error::other("protocol not available")),
            Target::Tcp { authority } => {
                let forwarding = self
                    .proxy
                    .as_ref()
                    .filter(|proxy| proxy.kind != Kind::Socks5);
                proxied = forwarding.is_some();
                timeout(DIAL_TIMEOUT, async {
                    match (forwarding, &self.proxy) {
                        (Some(proxy), _) => dial_proxy(proxy, self.proxy_tls.clone()).await,
                        (None, Some(proxy)) => socks(proxy, "http", authority).await,
                        (None, None) => Ok(plain(TcpStream::connect(authority).await?)),
                    }
                })
                .await
                .map_err(|_| timed_out())??
            }
            Target::Tls { authority, .. } => Box::new(self.tls_stream(authority).await?),
            Target::Ssh { argv } => {
                let link = ProcessLink {
                    argv: argv.iter().map(Into::into).collect(),
                    ..ProcessLink::default()
                };
                let dialed = link.dial(&CancellationToken::new()).await?;
                // It ends when the link is dropped, which kills the process group.
                let driver = dialed.driver;
                self.ctx.spawn("docker ssh", async move {
                    driver.await;
                    Ok(())
                });
                Box::new(dialed.link)
            }
        };
        Ok(Io { stream, proxied })
    }

    async fn tls_stream(
        &self,
        authority: &str,
    ) -> io::Result<tokio_rustls::client::TlsStream<Box<dyn Stream>>> {
        let tcp = timeout(DIAL_TIMEOUT, async {
            match &self.proxy {
                Some(proxy) if proxy.kind == Kind::Socks5 => socks(proxy, "https", authority).await,
                Some(proxy) => tunnel(proxy, self.proxy_tls.clone(), authority).await,
                None => Ok(plain(TcpStream::connect(authority).await?)),
            }
        })
        .await
        .map_err(|_| timed_out())??;
        let name = ServerName::try_from(host_of(authority).to_owned()).map_err(io::Error::other)?;
        let config = settings(self.tls.clone())?;
        timeout(DIAL_TIMEOUT, TlsConnector::from(config).connect(name, tcp))
            .await
            .map_err(|_| timed_out())?
    }
}

fn settings(config: Option<Arc<ClientConfig>>) -> io::Result<Arc<ClientConfig>> {
    config.ok_or_else(|| io::Error::other("no TLS settings"))
}

fn plain(stream: TcpStream) -> Box<dyn Stream> {
    Box::new(stream)
}

/// The connection to the proxy itself.
async fn dial_proxy(proxy: &Proxy, tls: Option<Arc<ClientConfig>>) -> io::Result<Box<dyn Stream>> {
    let tcp = TcpStream::connect(proxy.address()).await?;
    if proxy.kind != Kind::Https {
        return Ok(plain(tcp));
    }
    let name = ServerName::try_from(proxy.host().to_owned()).map_err(io::Error::other)?;
    let stream = TlsConnector::from(settings(tls)?)
        .connect(name, tcp)
        .await?;
    Ok(Box::new(stream))
}

/// [`dial_proxy`] for `hyper-util`'s tunnel and SOCKS handshakes, which dial through a service.
#[derive(Clone)]
struct ProxyDial {
    proxy: Proxy,
    tls: Option<Arc<ClientConfig>>,
}

impl Service<Uri> for ProxyDial {
    type Response = TokioIo<Box<dyn Stream>>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = io::Result<Self::Response>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: Uri) -> Self::Future {
        let this = self.clone();
        Box::pin(async move { dial_proxy(&this.proxy, this.tls).await.map(TokioIo::new) })
    }
}

async fn through<S>(mut handshake: S, scheme: &str, authority: &str) -> io::Result<Box<dyn Stream>>
where
    S: Service<Uri, Response = TokioIo<Box<dyn Stream>>>,
    S::Error: std::error::Error + Send + Sync + 'static,
{
    let target = Uri::try_from(format!("{scheme}://{authority}/")).map_err(io::Error::other)?;
    std::future::poll_fn(|cx| handshake.poll_ready(cx))
        .await
        .map_err(io::Error::other)?;
    let stream = handshake.call(target).await.map_err(io::Error::other)?;
    Ok(stream.into_inner())
}

/// A `CONNECT` tunnel, for TLS through an HTTP or HTTPS proxy.
async fn tunnel(
    proxy: &Proxy,
    tls: Option<Arc<ClientConfig>>,
    authority: &str,
) -> io::Result<Box<dyn Stream>> {
    let dial = ProxyDial {
        proxy: proxy.clone(),
        tls,
    };
    let mut tunnel = Tunnel::new(proxy.uri.clone(), dial);
    if let Some(auth) = &proxy.auth {
        tunnel = tunnel.with_auth(auth.clone());
    }
    through(tunnel, "https", authority).await
}

async fn socks(proxy: &Proxy, scheme: &str, authority: &str) -> io::Result<Box<dyn Stream>> {
    let dial = ProxyDial {
        proxy: proxy.clone(),
        tls: None,
    };
    let mut socks = SocksV5::new(proxy.uri.clone(), dial);
    if let Some((user, pass)) = &proxy.login {
        socks = socks.with_auth(user.clone(), pass.clone());
    }
    through(socks, scheme, authority).await
}

impl Service<Uri> for Connector {
    type Response = TokioIo<Io>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = io::Result<TokioIo<Io>>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: Uri) -> Self::Future {
        let this = self.clone();
        Box::pin(async move { this.open().await.map(TokioIo::new) })
    }
}

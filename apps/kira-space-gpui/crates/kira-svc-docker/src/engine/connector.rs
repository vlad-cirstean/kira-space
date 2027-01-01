//! Opens one connection to the engine, for `hyper`'s client.

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use hyper::Uri;
use hyper_util::client::legacy::connect::proxy::Tunnel;
use hyper_util::client::legacy::connect::{Connected, Connection, HttpConnector};
use hyper_util::rt::TokioIo;
use kira_runner_proto::transport::{ByteStream, ProcessLink, Transport as _};
use kira_service::Ctx;
use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpStream, UnixStream};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_util::sync::CancellationToken;
use tower_service::Service;

use super::endpoint::Target;
use super::proxy::{Proxy, host_of};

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

impl AsyncRead for Io {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Io {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[derive(Clone)]
pub(crate) struct Connector {
    pub(crate) ctx: Ctx,
    pub(crate) target: Arc<Target>,
    pub(crate) tls: Option<Arc<ClientConfig>>,
    pub(crate) proxy: Option<Proxy>,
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
                let address = match &self.proxy {
                    Some(proxy) => {
                        proxied = true;
                        proxy_address(&proxy.uri)
                    }
                    None => authority.clone(),
                };
                Box::new(
                    timeout(DIAL_TIMEOUT, TcpStream::connect(address))
                        .await
                        .map_err(|_| timed_out())??,
                )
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
                Box::new(Link(dialed.link))
            }
        };
        Ok(Io { stream, proxied })
    }

    async fn tls_stream(
        &self,
        authority: &str,
    ) -> io::Result<tokio_rustls::client::TlsStream<TcpStream>> {
        let tcp = timeout(DIAL_TIMEOUT, async {
            match &self.proxy {
                Some(proxy) => tunnel(proxy, authority).await,
                None => TcpStream::connect(authority).await,
            }
        })
        .await
        .map_err(|_| timed_out())??;
        let name = ServerName::try_from(host_of(authority).to_owned()).map_err(io::Error::other)?;
        let config = self
            .tls
            .clone()
            .ok_or_else(|| io::Error::other("no TLS settings"))?;
        timeout(DIAL_TIMEOUT, TlsConnector::from(config).connect(name, tcp))
            .await
            .map_err(|_| timed_out())?
    }
}

fn proxy_address(uri: &Uri) -> String {
    let host = uri.host().unwrap_or_default();
    format!("{host}:{}", uri.port_u16().unwrap_or(80))
}

/// A `CONNECT` tunnel, for TLS through a proxy.
async fn tunnel(proxy: &Proxy, authority: &str) -> io::Result<TcpStream> {
    let mut tunnel = Tunnel::new(proxy.uri.clone(), HttpConnector::new());
    if let Some(auth) = &proxy.auth {
        tunnel = tunnel.with_auth(auth.clone());
    }
    let target = Uri::try_from(format!("https://{authority}/")).map_err(io::Error::other)?;
    std::future::poll_fn(|cx| tunnel.poll_ready(cx))
        .await
        .map_err(io::Error::other)?;
    let stream = tunnel.call(target).await.map_err(io::Error::other)?;
    Ok(stream.into_inner())
}

/// A runner link as a plain stream.
struct Link(Box<dyn ByteStream>);

impl AsyncRead for Link {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Link {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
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

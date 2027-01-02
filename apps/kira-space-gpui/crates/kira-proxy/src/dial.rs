use std::io;
use std::sync::Arc;

use hyper::Uri;
use hyper_util::client::legacy::connect::proxy::{SocksV5, Tunnel};
use hyper_util::rt::TokioIo;
use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tower_service::Service;

use super::{Kind, Proxy};

/// A connection, whatever carries it.
pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

/// The connection to the proxy itself.
pub async fn dial_proxy(
    proxy: &Proxy,
    tls: Option<Arc<ClientConfig>>,
) -> io::Result<Box<dyn Stream>> {
    let tcp = TcpStream::connect(proxy.address()).await?;
    if proxy.kind != Kind::Https {
        return Ok(Box::new(tcp));
    }
    let name = ServerName::try_from(proxy.host().to_owned()).map_err(io::Error::other)?;
    let stream = TlsConnector::from(tls.ok_or_else(|| io::Error::other("no TLS settings"))?)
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

/// Implements `tower`'s `Service<Uri>` on `$dialer` as a service that is always ready and dials
/// afresh on each call. The caller depends on `hyper`, `hyper-util` and `tower-service`.
#[macro_export]
macro_rules! dial_service {
    ($dialer:ty, $io:ty, |$this:ident| $dial:expr) => {
        impl tower_service::Service<hyper::Uri> for $dialer {
            type Response = hyper_util::rt::TokioIo<$io>;
            type Error = std::io::Error;
            type Future =
                std::pin::Pin<Box<dyn Future<Output = std::io::Result<Self::Response>> + Send>>;

            fn poll_ready(
                &mut self,
                _: &mut std::task::Context<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::task::Poll::Ready(Ok(()))
            }

            fn call(&mut self, _: hyper::Uri) -> Self::Future {
                let $this = self.clone();
                Box::pin(async move { $dial.await.map(hyper_util::rt::TokioIo::new) })
            }
        }
    };
}

dial_service!(ProxyDial, Box<dyn Stream>, |this| dial_proxy(
    &this.proxy,
    this.tls
));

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

/// A `CONNECT` tunnel to `authority` through an HTTP or HTTPS proxy.
pub async fn tunnel(
    proxy: &Proxy,
    tls: Option<Arc<ClientConfig>>,
    authority: &str,
) -> io::Result<Box<dyn Stream>> {
    let mut tunnel = Tunnel::new(
        proxy.uri.clone(),
        ProxyDial {
            proxy: proxy.clone(),
            tls,
        },
    );
    if let Some(auth) = &proxy.auth {
        tunnel = tunnel.with_auth(auth.clone());
    }
    through(tunnel, "https", authority).await
}

/// `authority` through a SOCKS5 proxy, which resolves its name.
pub async fn socks(proxy: &Proxy, scheme: &str, authority: &str) -> io::Result<Box<dyn Stream>> {
    let mut socks = SocksV5::new(
        proxy.uri.clone(),
        ProxyDial {
            proxy: proxy.clone(),
            tls: None,
        },
    );
    if let Some((user, pass)) = &proxy.login {
        socks = socks.with_auth(user.clone(), pass.clone());
    }
    through(socks, scheme, authority).await
}

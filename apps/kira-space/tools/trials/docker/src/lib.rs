//! Docker trial: `bollard` behind Kira's own endpoint and transport. The library is handed a
//! resolved endpoint and searches for nothing.

use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::task::{Context, Poll};

use bollard::{BollardRequest, Docker};
use bytes::Bytes;
use http_body_util::{BodyExt as _, Either, Full};
use hyper::body::Incoming;
use hyper::{Request, Response, Uri};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::{Connected, Connection};
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::{DigitallySignedStruct, SignatureScheme};
use rustls_pki_types::pem::PemObject as _;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub type Error = Box<dyn std::error::Error + Send + Sync>;

const TIMEOUT_SECS: u64 = 120;

#[derive(Clone, Debug)]
pub struct Tls {
    /// Trust roots. Only these: the system store is not added.
    pub ca: Option<PathBuf>,
    pub client: Option<(PathBuf, PathBuf)>,
    pub skip_verify: bool,
}

#[derive(Clone, Debug)]
pub enum Endpoint {
    Unix(PathBuf),
    Tcp(String),
    Tls(String, Tls),
    /// `program` is `ssh`, resolved by the caller.
    Ssh {
        program: PathBuf,
        destination: String,
    },
}

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub struct Io(Box<dyn Stream>);

impl Connection for Io {
    fn connected(&self) -> Connected {
        Connected::new()
    }
}

impl AsyncRead for Io {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Io {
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

#[derive(Debug)]
struct NoVerify(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for NoVerify {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// PEM files are read by the TLS library from their paths.
fn tls_config(tls: &Tls) -> Result<rustls::ClientConfig, Error> {
    // ring, not the recommended aws-lc-rs: no C build needed.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?;
    let builder = if tls.skip_verify {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
    } else {
        let mut roots = rustls::RootCertStore::empty();
        if let Some(ca) = &tls.ca {
            for cert in CertificateDer::pem_file_iter(ca)? {
                roots.add(cert?)?;
            }
        }
        builder.with_root_certificates(roots)
    };
    Ok(match &tls.client {
        Some((cert, key)) => builder.with_client_auth_cert(
            CertificateDer::pem_file_iter(cert)?.collect::<Result<_, _>>()?,
            PrivateKeyDer::from_pem_file(key)?,
        )?,
        None => builder.with_no_client_auth(),
    })
}

/// `ssh <destination> docker system dial-stdio`, the child killed when the connection drops.
fn dial_stdio(program: &Path, destination: &str) -> io::Result<Box<dyn Stream>> {
    let mut child = tokio::process::Command::new(program)
        .args(["-o", "ConnectTimeout=30", "-T", "--", destination])
        .args(["docker", "system", "dial-stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    Ok(Box::new(Child {
        stdin: Some(stdin),
        stdout,
        _child: child,
    }))
}

struct Child {
    stdin: Option<tokio::process::ChildStdin>,
    stdout: tokio::process::ChildStdout,
    _child: tokio::process::Child,
}

impl AsyncRead for Child {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdout).poll_read(cx, buf)
    }
}

impl AsyncWrite for Child {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match &mut self.stdin {
            Some(s) => Pin::new(s).poll_write(cx, buf),
            None => Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
        }
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.stdin {
            Some(s) => Pin::new(s).poll_flush(cx),
            None => Poll::Ready(Ok(())),
        }
    }
    /// Closing the pipe is the only half-close a child has.
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Some(s) = &mut self.stdin {
            std::task::ready!(Pin::new(s).poll_flush(cx))?;
            self.stdin = None;
        }
        Poll::Ready(Ok(()))
    }
}

#[derive(Clone)]
struct Connector(Arc<Endpoint>);

impl tower_service::Service<Uri> for Connector {
    type Response = TokioIo<Io>;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<TokioIo<Io>, Error>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _: Uri) -> Self::Future {
        let endpoint = self.0.clone();
        Box::pin(async move {
            let stream: Box<dyn Stream> = match &*endpoint {
                Endpoint::Unix(path) => Box::new(tokio::net::UnixStream::connect(path).await?),
                Endpoint::Tcp(addr) => Box::new(tokio::net::TcpStream::connect(addr).await?),
                Endpoint::Tls(addr, tls) => {
                    let tcp = tokio::net::TcpStream::connect(addr).await?;
                    let host = addr.rsplit_once(':').map_or(addr.as_str(), |(h, _)| h);
                    let name = ServerName::try_from(host.to_owned())?;
                    let connector = tokio_rustls::TlsConnector::from(Arc::new(tls_config(tls)?));
                    Box::new(connector.connect(name, tcp).await?)
                }
                Endpoint::Ssh {
                    program,
                    destination,
                } => dial_stdio(program, destination)?,
            };
            Ok(TokioIo::new(Io(stream)))
        })
    }
}

type Body = Either<Full<Bytes>, http_body_util::StreamBody<BodyStream>>;
type BodyStream =
    Pin<Box<dyn futures_core::Stream<Item = Result<hyper::body::Frame<Bytes>, io::Error>> + Send>>;

/// One connected engine: the library's client and the transport it runs on.
pub struct Engine {
    pub docker: Docker,
    client: Client<Connector, Body>,
}

impl Engine {
    pub async fn connect(endpoint: Endpoint) -> Result<Self, Error> {
        let mut builder = Client::builder(TokioExecutor::new());
        if matches!(endpoint, Endpoint::Ssh { .. }) {
            // A pooled connection would keep its ssh child after the call.
            builder.pool_max_idle_per_host(0);
        }
        let client: Client<Connector, Body> = builder.build(Connector(Arc::new(endpoint)));
        let transport = client.clone();
        let docker = Docker::connect_with_custom_transport(
            move |req: BollardRequest| {
                let client = transport.clone();
                async move { client.request(req).await.map_err(Into::into) }
            },
            Some("http://docker"),
            TIMEOUT_SECS,
            bollard::API_DEFAULT_VERSION,
        )?
        .negotiate_version()
        .await?;
        Ok(Self { docker, client })
    }

    pub fn version(&self) -> String {
        let v = self.docker.client_version();
        format!("{}.{}", v.major_version, v.minor_version)
    }

    /// The engine's answer as sent, for the inspect view and for what the typed models refuse.
    pub async fn raw_get(&self, path: &str) -> Result<(u16, Bytes), Error> {
        let uri = format!("http://docker/v{}{path}", self.version());
        let res: Response<Incoming> = self
            .client
            .request(Request::get(uri).body(Either::Left(Full::default()))?)
            .await?;
        let status = res.status().as_u16();
        Ok((status, res.into_body().collect().await?.to_bytes()))
    }
}

//! One connected engine: the library's client and the transport under it, plus raw calls for the
//! answers its types would refuse.

use std::sync::Arc;
use std::time::Duration;

use bollard::{BollardRequest, Docker};
use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt as _, Full};
use hyper::body::Incoming;
use hyper::header::{CONTENT_TYPE, PROXY_AUTHORIZATION};
use hyper::http::uri::PathAndQuery;
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::client::legacy::Client as Http;
use hyper_util::rt::{TokioExecutor, TokioTimer};
use kira_service::{Ctx, ServiceError};
use kira_wire::docker::Endpoint;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;

use kira_proxy::{Kind, Proxy};

use super::connector::Connector;
use super::endpoint::{Env, Resolved, Target};
use super::error::EngineError;
use super::tls;

type BoxError = Box<dyn std::error::Error + Send + Sync>;
type Body = UnsyncBoxBody<Bytes, BoxError>;

/// A streamed answer.
pub type RawBody = Incoming;

/// Above the longest limit a caller sets, so that the caller's is the one that ends a call.
const LIBRARY_TIMEOUT_SECS: u64 = 600;
const IDLE: Duration = Duration::from_secs(30);

/// What a path segment keeps as it is.
const SEGMENT: AsciiSet = NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b':')
    .remove(b'@');
/// An image reference keeps its slashes.
const REFERENCE: AsciiSet = SEGMENT.remove(b'/');

/// `text` as one segment of a request path; `keep_slash` for an image reference.
pub(crate) fn escape(text: &str, keep_slash: bool) -> Result<String, EngineError> {
    if text.is_empty() || text.split('/').any(|part| part == "." || part == "..") {
        return Err(ServiceError::contract(format!("invalid name {text:?}")).into());
    }
    let set = if keep_slash { &REFERENCE } else { &SEGMENT };
    Ok(utf8_percent_encode(text, set).to_string())
}

/// Puts `prefix` before the path of `uri`.
fn prefixed(uri: &mut Uri, prefix: &str) {
    let mut parts = uri.clone().into_parts();
    let rest = parts
        .path_and_query
        .as_ref()
        .map_or("/", PathAndQuery::as_str);
    if let Ok(path) = format!("{prefix}{rest}").parse() {
        parts.path_and_query = Some(path);
        if let Ok(built) = Uri::from_parts(parts) {
            *uri = built;
        }
    }
}

pub struct Client {
    docker: Docker,
    http: Http<Connector, Body>,
    /// Scheme and authority of every request.
    base: String,
    /// For a plain request through a proxy; a tunnel carries its own.
    proxy_auth: Option<hyper::header::HeaderValue>,
    endpoint: Endpoint,
}

fn full(bytes: Bytes) -> Body {
    Full::new(bytes)
        .map_err(|never| match never {})
        .boxed_unsync()
}

fn proxy_for(env: &Env, tls: bool, authority: &str) -> Result<Option<Proxy>, EngineError> {
    kira_proxy::lookup(&|name| env.var(name), tls, authority).map_err(EngineError::transport)
}

impl Client {
    /// Builds the transport and agrees the API version with the engine. `ctx` runs what a
    /// connection needs beside it.
    pub async fn connect(ctx: &Ctx, env: &Env, resolved: Resolved) -> Result<Self, EngineError> {
        let Resolved {
            endpoint,
            target,
            prefix,
        } = resolved;
        let (base, tls, proxy) = match &target {
            Target::Tcp { authority } => (
                format!("http://{authority}"),
                None,
                proxy_for(env, false, authority)?,
            ),
            Target::Tls {
                authority,
                files,
                skip_verify,
            } => (
                format!("https://{authority}"),
                Some(tls::config(files, *skip_verify)?),
                proxy_for(env, true, authority)?,
            ),
            Target::Unix(_) | Target::Npipe | Target::Ssh { .. } => {
                ("http://docker".to_owned(), None, None)
            }
        };
        // As Go's transport: the engine's TLS settings, or the system's roots for a plain one.
        let proxy_tls = match &proxy {
            Some(proxy) if proxy.kind == Kind::Https => Some(match &tls {
                Some(tls) => tls.clone(),
                None => kira_proxy::system_tls().map_err(EngineError::transport)?,
            }),
            _ => None,
        };
        let proxy_auth = match &target {
            Target::Tcp { .. } => proxy.as_ref().and_then(|proxy| proxy.auth.clone()),
            _ => None,
        };
        let mut builder = Http::builder(TokioExecutor::new());
        // An idle connection serves the next call: an ssh one costs a login. It goes, with its
        // child, after the time Go keeps one.
        builder
            .pool_idle_timeout(IDLE)
            .pool_timer(TokioTimer::new());
        let http: Http<Connector, Body> = builder.build(Connector {
            ctx: ctx.clone(),
            target: Arc::new(target),
            tls,
            proxy,
            proxy_tls,
        });
        let transport = http.clone();
        let under = prefix.clone();
        let auth = proxy_auth.clone();
        let docker = Docker::connect_with_custom_transport(
            move |request: BollardRequest| {
                let client = transport.clone();
                let mut request =
                    request.map(|body| body.map_err(Into::<BoxError>::into).boxed_unsync());
                if !under.is_empty() {
                    // The library sets the path itself, so a host's own is put before it here.
                    prefixed(request.uri_mut(), &under);
                }
                if let Some(auth) = &auth {
                    request
                        .headers_mut()
                        .insert(PROXY_AUTHORIZATION, auth.clone());
                }
                async move { client.request(request).await.map_err(Into::into) }
            },
            Some(base.clone()),
            LIBRARY_TIMEOUT_SECS,
            bollard::API_DEFAULT_VERSION,
        )?
        .negotiate_version()
        .await?;
        Ok(Self {
            docker,
            http,
            base: format!("{base}{prefix}"),
            proxy_auth,
            endpoint,
        })
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub fn docker(&self) -> &Docker {
        &self.docker
    }

    pub fn version(&self) -> String {
        let version = self.docker.client_version();
        format!("{}.{}", version.major_version, version.minor_version)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response<Incoming>, EngineError> {
        let uri = format!("{}/v{}{path}", self.base, self.version());
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(auth) = &self.proxy_auth {
            request = request.header(PROXY_AUTHORIZATION, auth.clone());
        }
        let bytes = match body {
            Some(value) => {
                request = request.header(CONTENT_TYPE, "application/json");
                Bytes::from(serde_json::to_vec(value).map_err(EngineError::transport)?)
            }
            None => Bytes::new(),
        };
        let request = request.body(full(bytes)).map_err(EngineError::transport)?;
        let response = self
            .http
            .request(request)
            .await
            .map_err(EngineError::transport)?;
        let status = response.status();
        // "Already started" and "already stopped" are no failures.
        if status.is_success() || status == StatusCode::NOT_MODIFIED {
            return Ok(response);
        }
        let bytes = response
            .into_body()
            .collect()
            .await
            .map_err(EngineError::transport)?
            .to_bytes();
        let message = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|value| value.get("message")?.as_str().map(str::to_owned))
            .unwrap_or_else(|| String::from_utf8_lossy(&bytes).trim().to_owned());
        Err(EngineError::Api {
            status: status.as_u16(),
            message,
        })
    }

    /// `path` starts after the version, query included.
    pub async fn raw(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Bytes, EngineError> {
        let response = self.send(method, path, body).await?;
        let collected = response.into_body().collect().await;
        Ok(collected.map_err(EngineError::transport)?.to_bytes())
    }

    pub async fn get(&self, path: &str) -> Result<Bytes, EngineError> {
        self.raw(Method::GET, path, None).await
    }

    pub async fn get_json(&self, path: &str) -> Result<Value, EngineError> {
        serde_json::from_slice(&self.get(path).await?).map_err(EngineError::transport)
    }

    pub async fn stream(&self, path: &str) -> Result<RawBody, EngineError> {
        Ok(self.send(Method::GET, path, None).await?.into_body())
    }

    /// The engine's highest API version.
    pub async fn ping(&self) -> Result<String, EngineError> {
        let response = self.send(Method::GET, "/_ping", None).await?;
        let version = response.headers().get("api-version");
        Ok(version
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned())
    }
}

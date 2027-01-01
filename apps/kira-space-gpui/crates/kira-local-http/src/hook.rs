//! The checks of a request that posts an agent's hook event: the one place that takes a terminal
//! id and its token off a request.

use http_body_util::{BodyExt as _, LengthLimitError, Limited};
use hyper::body::Body;
use hyper::header::HeaderName;
use hyper::{Method, Request, StatusCode};
use kira_process::socket::Tokens;

use crate::bearer::Bearer;

/// The terminal the event belongs to.
pub const TERMINAL_HEADER: &str = "x-kira-terminal";

/// A request of a terminal that holds its own token.
pub struct Admitted {
    pub terminal: String,
}

/// Checks path, method, terminal header and token, in that order, before any of the body is read.
/// The token is bound to the terminal, so one agent cannot post for another's.
pub fn admit<B>(request: &Request<B>, tokens: &Tokens, path: &str) -> Result<Admitted, StatusCode> {
    if request.uri().path() != path {
        return Err(StatusCode::NOT_FOUND);
    }
    if request.method() != Method::POST {
        return Err(StatusCode::METHOD_NOT_ALLOWED);
    }
    let terminal = request
        .headers()
        .get(HeaderName::from_static(TERMINAL_HEADER))
        .and_then(|value| value.to_str().ok())
        .filter(|id| !id.is_empty())
        .ok_or(StatusCode::BAD_REQUEST)?;
    let valid = Bearer::of(request.headers())
        .is_some_and(|token| tokens.valid_for(terminal, token.expose()));
    if !valid {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(Admitted {
        terminal: terminal.to_owned(),
    })
}

/// The whole body, or 413 past `limit` and 400 when it breaks off.
pub async fn read_body<B>(body: B, limit: usize) -> Result<Vec<u8>, StatusCode>
where
    B: Body,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    match Limited::new(body, limit).collect().await {
        Ok(body) => Ok(body.to_bytes().to_vec()),
        Err(error) if error.is::<LengthLimitError>() => Err(StatusCode::PAYLOAD_TOO_LARGE),
        Err(_) => Err(StatusCode::BAD_REQUEST),
    }
}

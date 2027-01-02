//! The two reads of the updater, the app's only HTTP client. TLS checks are always on and the proxy
//! comes from the environment.

use std::fmt;
use std::time::Duration;

use reqwest::{Client, Response, StatusCode};

/// Why a read failed, without a URL: the text reaches the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    RateLimited,
    TimedOut,
    Offline,
    Status(u16),
    Unknown(String),
}

impl Cause {
    /// What the failed check says.
    pub(crate) fn short(&self) -> String {
        match self {
            Self::RateLimited => "rate limited".into(),
            Self::TimedOut => "timed out".into(),
            Self::Offline => "offline".into(),
            Self::Status(code) => format!("unexpected status {code}"),
            Self::Unknown(_) => "unknown error".into(),
        }
    }
}

/// The whole of it, for the log and the download failure.
impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(text) => f.write_str(text),
            other => f.write_str(&other.short()),
        }
    }
}

impl From<reqwest::Error> for Cause {
    fn from(error: reqwest::Error) -> Self {
        let error = error.without_url();
        if error.is_timeout() {
            Self::TimedOut
        } else if error.is_connect() {
            Self::Offline
        } else {
            Self::Unknown(error.to_string())
        }
    }
}

fn rate_limited(response: &Response) -> bool {
    let status = response.status();
    status == StatusCode::TOO_MANY_REQUESTS
        || (status == StatusCode::FORBIDDEN
            && response
                .headers()
                .get("x-ratelimit-remaining")
                .is_some_and(|left| left.as_bytes() == b"0"))
}

/// The body of `url`, of at most one byte over `limit`, so that a caller can tell a body that is
/// too long from one that was cut.
pub(crate) async fn get(
    url: &str,
    agent: &str,
    limit: usize,
    timeout: Duration,
) -> Result<Vec<u8>, Cause> {
    let client = Client::builder().user_agent(agent).build()?;
    let mut response = client.get(url).timeout(timeout).send().await?;
    if rate_limited(&response) {
        return Err(Cause::RateLimited);
    }
    if response.status() != StatusCode::OK {
        return Err(Cause::Status(response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        let room = limit + 1 - body.len();
        body.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if body.len() > limit {
            break;
        }
    }
    Ok(body)
}

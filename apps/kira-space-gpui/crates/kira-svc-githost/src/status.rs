//! The actionability of a host call.

use jiff::Timestamp;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Ok,
    NotFound,
    Unauthenticated,
    Forbidden,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::NotFound => "notFound",
            Self::Unauthenticated => "unauthenticated",
            Self::Forbidden => "forbidden",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub kind: Kind,
    pub path: String,
    pub version: String,
    pub host: String,
    pub account: String,
    /// The CLI's account scope, for hosts that sign in per organization.
    pub site: String,
    pub probed: Vec<String>,
    pub reason: String,
    /// Arms the per repository breaker.
    pub rate_limited: bool,
    /// When a rate limited call may retry, if the host said.
    pub reset_at: Option<Timestamp>,
    /// The repository is not found or not visible.
    pub gone: bool,
}

impl Status {
    pub fn new(kind: Kind, host: &str, reason: impl Into<String>) -> Self {
        Self {
            kind,
            host: host.to_owned(),
            reason: reason.into(),
            ..Self::default()
        }
    }

    pub fn ok(&self) -> bool {
        self.kind == Kind::Ok
    }
}

/// A value, or why there is none. Boxed: a [`Status`] is large.
pub type Answer<T> = Result<T, Box<Status>>;

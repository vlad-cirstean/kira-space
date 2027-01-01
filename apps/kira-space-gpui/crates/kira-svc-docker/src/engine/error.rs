//! What a call to the engine fails with, and how that becomes the wire's error.

use std::error::Error as StdError;
use std::io;

use bollard::errors::Error as Bollard;
use kira_messages::messages::catalog::backend::CORE_DOCKER_NOT_FOUND_BODY;
use kira_service::{ServiceError, codes};
use kira_wire::docker::Endpoint;

use super::endpoint::Env;

type Cause = Box<dyn StdError + Send + Sync>;

#[derive(Debug)]
pub enum EngineError {
    /// Already the wire's own error.
    Service(ServiceError),
    /// The engine answered and refused.
    Api { status: u16, message: String },
    /// No usable answer: the connection, TLS or the protocol failed.
    Transport { text: String, source: Cause },
    /// Our own time limit.
    Timeout,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Service(error) => f.write_str(&error.message),
            Self::Api { message, .. } => write!(f, "Error response from daemon: {message}"),
            Self::Transport { text, .. } => f.write_str(text),
            Self::Timeout => f.write_str("context deadline exceeded"),
        }
    }
}

impl From<ServiceError> for EngineError {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}

impl From<io::Error> for EngineError {
    fn from(error: io::Error) -> Self {
        Self::transport(error)
    }
}

impl From<Bollard> for EngineError {
    fn from(error: Bollard) -> Self {
        match error {
            Bollard::DockerResponseServerError {
                status_code,
                message,
            } => Self::Api {
                status: status_code,
                message,
            },
            Bollard::RequestTimeoutError => Self::Timeout,
            other => Self::transport(other),
        }
    }
}

impl EngineError {
    pub fn transport(source: impl StdError + Send + Sync + 'static) -> Self {
        // The outer texts name the library; the innermost one says what went wrong.
        let mut text = source.to_string();
        let mut next = source.source();
        while let Some(inner) = next {
            let inner_text = inner.to_string();
            if !text.contains(&inner_text) {
                text = format!("{text}: {inner_text}");
            }
            next = inner.source();
        }
        Self::Transport {
            text,
            source: Box::new(source),
        }
    }

    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Api { status: 404, .. })
    }

    /// Why the engine is unavailable: the first class that fits the error's chain.
    pub fn reason(&self, endpoint: &Endpoint, env: &Env) -> &'static str {
        let chain = Chain::of(self);
        if chain.tls {
            "tls"
        } else if chain.permission {
            "permission-denied"
        } else if endpoint.remote {
            "unreachable"
        } else if chain.missing {
            if not_installed(endpoint, env) {
                "not-installed"
            } else {
                "daemon-down"
            }
        } else if chain.refused {
            "daemon-down"
        } else if chain.timeout {
            "unreachable"
        } else {
            "error"
        }
    }

    /// The wire's error for a call against `endpoint`.
    pub fn into_service(self, endpoint: &Endpoint, env: &Env) -> ServiceError {
        match self {
            Self::Service(error) => error,
            Self::Api { status: 404, .. } => {
                ServiceError::text(codes::NOT_FOUND, CORE_DOCKER_NOT_FOUND_BODY.text())
            }
            Self::Api {
                status: 400 | 403, ..
            } => ServiceError::new(codes::BAD_REQUEST, self.to_string()),
            Self::Api { status: 409, .. } => ServiceError::new(codes::CONFLICT, self.to_string()),
            other => {
                let connection = matches!(other, Self::Transport { .. } | Self::Timeout);
                let reason = other.reason(endpoint, env);
                if (!endpoint.remote || connection) && reason != "error" {
                    ServiceError::new(codes::UNAVAILABLE, other.to_string())
                        .with_details(serde_json::json!({ "reason": reason }))
                } else {
                    ServiceError::new(codes::INTERNAL, other.to_string())
                }
            }
        }
    }
}

/// A missing unix socket with no config folder: Docker was never set up.
fn not_installed(endpoint: &Endpoint, env: &Env) -> bool {
    endpoint.source != "selected" && endpoint.source != "env" && !env.exists(&env.config_dir())
}

#[derive(Default)]
struct Chain {
    tls: bool,
    permission: bool,
    missing: bool,
    refused: bool,
    timeout: bool,
}

impl Chain {
    fn of(error: &EngineError) -> Self {
        let mut found = Self::default();
        match error {
            EngineError::Timeout => found.timeout = true,
            EngineError::Transport { source, .. } => {
                let mut next: Option<&(dyn StdError + 'static)> = Some(source.as_ref());
                while let Some(error) = next {
                    found.read(error);
                    next = error.source();
                }
            }
            _ => {}
        }
        found
    }

    fn read(&mut self, error: &(dyn StdError + 'static)) {
        if error.downcast_ref::<rustls::Error>().is_some() {
            self.tls = true;
        }
        let Some(io) = error.downcast_ref::<io::Error>() else {
            return;
        };
        match io.kind() {
            io::ErrorKind::PermissionDenied => self.permission = true,
            io::ErrorKind::NotFound => self.missing = true,
            io::ErrorKind::ConnectionRefused => self.refused = true,
            io::ErrorKind::TimedOut => self.timeout = true,
            _ => {}
        }
        // An `io::Error`'s source skips the error it wraps.
        if let Some(inner) = io.get_ref() {
            self.read(inner);
        }
    }
}

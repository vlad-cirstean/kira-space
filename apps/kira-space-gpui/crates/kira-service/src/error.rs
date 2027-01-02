//! What a service answers when it fails: the wire error, plus a cause that is only logged.

use std::error::Error;
use std::fmt::Display;

use kira_backend::message::WireError;
use kira_messages::text::backend::{ErrorDisconnectedBody, ErrorNotFoundBody};
use kira_wire::Json;

pub use kira_backend::codes;

/// It is no `std::error::Error`, so that `?` turns any other error into `E_INTERNAL` with its
/// text.
#[derive(Debug)]
pub struct ServiceError {
    pub code: String,
    pub message: String,
    /// Boxed: a `Json` grows with the features the build turns on, and every result carries this.
    pub details: Option<Box<Json>>,
    cause: Option<Box<dyn Error + Send + Sync>>,
}

impl ServiceError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            details: None,
            cause: None,
        }
    }

    /// A failure whose message is catalog text.
    pub fn text(code: impl Into<String>, text: impl Display) -> Self {
        Self::new(code, text.to_string())
    }

    /// A caller bug (the UI always sets the value): developer text, in English.
    pub fn contract(message: impl Into<String>) -> Self {
        Self::new(codes::CONTRACT, message)
    }

    pub fn required(field: &str) -> Self {
        Self::contract(format!("{field} is required"))
    }

    /// Refuses an empty `value` of the argument `field`.
    pub fn require(value: &str, field: &str) -> Result<(), Self> {
        if value.is_empty() {
            return Err(Self::required(field));
        }
        Ok(())
    }

    pub fn disconnected(name: &str) -> Self {
        Self::text(codes::DISCONNECTED, ErrorDisconnectedBody { name: &name })
    }

    /// A named thing that does not exist, so a view tells it from a passing failure.
    pub fn not_found_named(name: &str) -> Self {
        Self::text(codes::NOT_FOUND, ErrorNotFoundBody { name: &name })
    }

    pub fn with_details(mut self, details: Json) -> Self {
        self.details = Some(Box::new(details));
        self
    }

    /// Kept for the log; the caller never sees it.
    pub fn with_cause(mut self, cause: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        self.cause = Some(cause.into());
        self
    }

    pub fn cause(&self) -> Option<&(dyn Error + Send + Sync)> {
        self.cause.as_deref()
    }

    pub fn from_wire(error: WireError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            details: error.details.map(Box::new),
            cause: None,
        }
    }

    pub fn into_wire(self) -> WireError {
        WireError {
            code: self.code,
            message: self.message,
            details: self.details.map(|details| *details),
        }
    }
}

impl<E: Error + Send + Sync + 'static> From<E> for ServiceError {
    fn from(error: E) -> Self {
        Self::new(codes::INTERNAL, error.to_string()).with_cause(error)
    }
}

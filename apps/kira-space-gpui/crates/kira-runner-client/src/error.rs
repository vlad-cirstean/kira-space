//! What a call, a dial or a session ends with.

use std::fmt;
use std::io;
use std::sync::Arc;

use kira_runner_proto::{HandshakeError, ProtoError, message};

/// The error of a caller's own handler or store.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Why a link could not be opened.
#[derive(Debug)]
pub enum DialError {
    /// The transport could not reach the runner.
    Dial {
        name: String,
        error: io::Error,
    },
    Handshake(HandshakeError),
    /// The multiplexer or its control stream could not start.
    Mux(io::Error),
    /// The runner refused the desktop role.
    Serve(Box<Error>),
    Cancelled,
}

impl DialError {
    /// Whether retrying cannot help: the peer is no runner, or refused this version.
    pub fn permanent(&self) -> bool {
        matches!(
            self,
            Self::Handshake(HandshakeError::Rejected { .. } | HandshakeError::BadMagic)
        )
    }

    /// For a log line: the kind of failure, never a peer's words.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Dial { .. } => "dial",
            Self::Handshake(_) => "handshake",
            Self::Mux(_) => "mux",
            Self::Serve(_) => "serve",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for DialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dial { name, error } => write!(f, "dial {name}: {error}"),
            Self::Handshake(error) => write!(f, "{error}"),
            Self::Mux(error) => write!(f, "{error}"),
            Self::Serve(error) => write!(f, "{error}"),
            Self::Cancelled => f.write_str("context canceled"),
        }
    }
}

impl std::error::Error for DialError {}

/// A failed call, or why a session or a client ended.
#[derive(Clone, Debug)]
pub enum Error {
    /// The link died before the answer arrived.
    LinkLost,
    /// Another client attached the session.
    Superseded,
    /// The runner's journal is behind what this client applied.
    Ahead,
    Closed,
    NotLinked,
    AlreadyOpen(String),
    /// A file changed under a chunked read on every pass.
    FileMoved,
    /// The runner answered with an error.
    Runner(message::Error),
    /// The runner refused this client, so no retry follows.
    Refused(Arc<DialError>),
    Detached(String),
    /// A frame that cannot be sent or read.
    Proto(Arc<ProtoError>),
    /// The runner answered with a message the request does not have.
    Unexpected(&'static str),
    Apply {
        seq: u64,
        error: Arc<BoxError>,
    },
    Repaint {
        seq: u64,
        error: Arc<BoxError>,
    },
    Persist {
        seq: u64,
        error: Arc<BoxError>,
    },
    LoadSeq {
        session: String,
        error: Arc<BoxError>,
    },
    /// The source of a streamed write ended or failed early.
    Upload {
        offset: u64,
        size: u64,
        error: Arc<io::Error>,
    },
    Io(Arc<io::Error>),
}

impl Error {
    pub(crate) fn io(error: io::Error) -> Self {
        Self::Io(Arc::new(error))
    }

    pub(crate) fn proto(error: ProtoError) -> Self {
        Self::Proto(Arc::new(error))
    }

    /// For a log line: the kind of failure, never a peer's words.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::LinkLost => "link lost",
            Self::Superseded => "superseded",
            Self::Ahead => "ahead",
            Self::Closed => "closed",
            Self::NotLinked => "not linked",
            Self::AlreadyOpen(_) => "already open",
            Self::FileMoved => "file moved",
            Self::Runner(_) => "runner",
            Self::Refused(_) => "refused",
            Self::Detached(_) => "detached",
            Self::Proto(_) => "proto",
            Self::Unexpected(_) => "unexpected",
            Self::Apply { .. } => "apply",
            Self::Repaint { .. } => "repaint",
            Self::Persist { .. } => "persist",
            Self::LoadSeq { .. } => "load seq",
            Self::Upload { .. } => "upload",
            Self::Io(_) => "io",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LinkLost => f.write_str("runner link lost"),
            Self::Superseded => f.write_str("runner session attached by another client"),
            Self::Ahead => f.write_str("runner journal is behind the client view"),
            Self::Closed => f.write_str("runner client closed"),
            Self::NotLinked => f.write_str("runner not connected"),
            Self::AlreadyOpen(session) => write!(f, "runner session already open: {session}"),
            Self::FileMoved => f.write_str("runner file changed while it was read"),
            Self::Runner(error) => write!(f, "{error}"),
            Self::Refused(error) => write!(f, "{error}"),
            Self::Detached(reason) => write!(f, "runner detached session: {reason}"),
            Self::Proto(error) => write!(f, "{error}"),
            Self::Unexpected(what) => write!(f, "runner sent an unexpected {what} answer"),
            Self::Apply { seq, error } => write!(f, "apply seq {seq}: {error}"),
            Self::Repaint { seq, error } => write!(f, "repaint seq {seq}: {error}"),
            Self::Persist { seq, error } => write!(f, "persist seq {seq}: {error}"),
            Self::LoadSeq { session, error } => {
                write!(f, "runner session {session}: load last seq: {error}")
            }
            Self::Upload {
                offset,
                size,
                error,
            } => {
                write!(f, "read upload at {offset} of {size}: ")?;
                match error.kind() {
                    io::ErrorKind::UnexpectedEof => f.write_str("unexpected EOF"),
                    _ => write!(f, "{error}"),
                }
            }
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::io(error)
    }
}

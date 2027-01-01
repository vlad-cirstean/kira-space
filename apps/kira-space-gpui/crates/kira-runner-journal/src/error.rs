use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    /// The payload exceeds [`MAX_PAYLOAD`](crate::MAX_PAYLOAD).
    TooLarge,
    Closed,
    /// The appended number is zero or not above the last one.
    Seq,
    /// A record or a gap payload fails its checks.
    BadRecord,
    /// The wait for disk space was cancelled; the record is not in the journal.
    Cancelled,
    /// A failed write could not be cut back, so the log refuses all further writes.
    Rollback(String),
    /// The record is written, under `seq`, but not known to be on disk.
    NotDurable {
        seq: u64,
        cause: Box<Error>,
    },
    Io(io::Error),
}

impl Error {
    pub fn is_disk_full(&self) -> bool {
        matches!(self, Self::Io(error) if error.kind() == io::ErrorKind::StorageFull)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("journal: payload too large"),
            Self::Closed => f.write_str("journal: closed"),
            Self::Seq => f.write_str("journal: seq not increasing"),
            Self::BadRecord => f.write_str("journal: bad record"),
            Self::Cancelled => f.write_str("journal: wait cancelled"),
            Self::Rollback(why) => write!(f, "journal: rollback {why}"),
            Self::NotDurable { seq, cause } => {
                write!(f, "journal: record {seq} not durable: {cause}")
            }
            Self::Io(error) => write!(f, "journal: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NotDurable { cause, .. } => Some(cause),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

//! Why a database could not be opened or upgraded. The texts are the Go app's.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// The part of an upgrade step that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Begin,
    Apply,
    Record,
    Commit,
    DisableForeignKeys,
    CheckForeignKeys,
    EnableForeignKeys,
}

#[derive(Debug)]
pub enum Error {
    TooNew {
        found: i64,
        known: i64,
    },
    TooOld {
        found: i64,
        baseline: i64,
    },
    Open {
        path: PathBuf,
        source: rusqlite::Error,
    },
    Chmod {
        path: PathBuf,
        source: io::Error,
    },
    /// `what` is "create", "seed" or "read".
    Version {
        what: &'static str,
        source: rusqlite::Error,
    },
    Step {
        name: &'static str,
        part: Part,
        source: rusqlite::Error,
    },
    /// The first row a step with foreign keys off left without its parent.
    Violation {
        name: &'static str,
        table: String,
        rowid: i64,
        parent: String,
    },
    Statement {
        sql: String,
        source: rusqlite::Error,
    },
    /// The caller's work around a step.
    Stage {
        name: &'static str,
        source: StageError,
    },
}

/// Why the work of [`crate::Stages`] failed.
#[derive(Debug)]
pub struct StageError {
    pub source: Box<dyn std::error::Error + Send + Sync>,
    pub disk_full: bool,
}

impl Error {
    pub fn disk_full(&self) -> bool {
        let sqlite = match self {
            Self::Chmod { source, .. } => return source.kind() == io::ErrorKind::StorageFull,
            Self::Open { source, .. }
            | Self::Version { source, .. }
            | Self::Step { source, .. }
            | Self::Statement { source, .. } => source,
            Self::TooNew { .. } | Self::TooOld { .. } | Self::Violation { .. } => return false,
            Self::Stage { source, .. } => return source.disk_full,
        };
        sqlite.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooNew { found, known } => write!(
                f,
                "sqlitex: database schema_version ({found}) is newer than this build knows about \
                 ({known}) — refusing to run against a downgraded app"
            ),
            Self::TooOld { found, baseline } => write!(
                f,
                "sqlitex: database schema_version ({found}) predates this build's baseline \
                 ({baseline}) — open it with the release that wrote the baseline first"
            ),
            Self::Open { path, source } => {
                write!(f, "sqlitex: open {}: {source}", path.display())
            }
            Self::Chmod { path, source } => {
                write!(f, "sqlitex: chmod {}: {source}", path.display())
            }
            Self::Version { what, source } => {
                write!(f, "sqlitex: {what} schema_version: {source}")
            }
            Self::Step { name, part, source } => {
                let what = match part {
                    Part::Begin => "begin migration",
                    Part::Apply => "apply migration",
                    Part::Record => "record migration",
                    Part::Commit => "commit migration",
                    Part::DisableForeignKeys => "disable foreign keys for migration",
                    Part::EnableForeignKeys => "re-enable foreign keys after migration",
                    Part::CheckForeignKeys => {
                        return write!(f, "sqlitex: migration {name}: foreign_key_check: {source}");
                    }
                };
                write!(f, "sqlitex: {what} {name}: {source}")
            }
            Self::Violation {
                name,
                table,
                rowid,
                parent,
            } => write!(
                f,
                "sqlitex: migration {name}: foreign key violation: table {table} rowid {rowid} \
                 references missing {parent}"
            ),
            Self::Statement { sql, source } => write!(f, "sqlitex: prepare {sql:?}: {source}"),
            Self::Stage { name, source } => {
                write!(f, "sqlitex: migration {name}: {}", source.source)
            }
        }
    }
}

impl std::error::Error for Error {}

//! No variant carries a column value: rows hold secrets.

use std::fmt;
use std::io;

use kira_files::FileError;

#[derive(Debug)]
pub enum Error {
    Store(kira_svc_store::Error),
    Sql(rusqlite::Error),
    File(FileError),
    Io(io::Error),
    /// The data program still has `data.lock`.
    Held,
    /// A column one file has and the other lacks.
    Columns {
        table: String,
        column: String,
    },
    /// A row without its parent. `rowid` is `None` for a table without rowids.
    Violation {
        table: String,
        rowid: Option<i64>,
    },
    /// The first row that is not the same in both files; `column` is `None` when one lacks it.
    Differs {
        table: String,
        rowid: Option<i64>,
        column: Option<String>,
    },
    StrayFile {
        name: &'static str,
    },
    ForeignKeysOn,
    NotPrepared,
    /// Rows of a shared table that changed after the comparison, so the removal left them.
    Changed {
        table: String,
    },
}

impl Error {
    pub fn disk_full(&self) -> bool {
        match self {
            Self::Store(error) => error.disk_full(),
            Self::Sql(error) => error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull),
            Self::File(error) => error.raw_os_error().is_some_and(|code| {
                io::Error::from_raw_os_error(code).kind() == io::ErrorKind::StorageFull
            }),
            Self::Io(error) => error.kind() == io::ErrorKind::StorageFull,
            Self::Held
            | Self::Columns { .. }
            | Self::Violation { .. }
            | Self::Differs { .. }
            | Self::StrayFile { .. }
            | Self::ForeignKeysOn
            | Self::NotPrepared
            | Self::Changed { .. } => false,
        }
    }
}

fn row(rowid: Option<i64>) -> String {
    rowid.map_or_else(|| "a row".to_owned(), |rowid| format!("row {rowid}"))
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("datamove: ")?;
        match self {
            Self::Store(error) => error.fmt(f),
            Self::Sql(error) => error.fmt(f),
            Self::File(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
            Self::Held => f.write_str("the data program still holds data.lock"),
            Self::Columns { table, column } => {
                write!(f, "column {column} of {table} is not in both databases")
            }
            &Self::Violation { ref table, rowid } => {
                write!(f, "{} of {table} has no parent", row(rowid))
            }
            &Self::Differs {
                ref table,
                rowid,
                ref column,
            } => match column {
                Some(column) => {
                    write!(f, "{} of {table} differs in column {column}", row(rowid))
                }
                None => write!(f, "{} of {table} is in one database only", row(rowid)),
            },
            Self::StrayFile { name } => write!(f, "{name} is in the way"),
            Self::ForeignKeysOn => f.write_str("foreign keys are on"),
            Self::NotPrepared => f.write_str("nothing was prepared"),
            Self::Changed { table } => write!(f, "{table} changed while its rows were moved"),
        }
    }
}

impl std::error::Error for Error {}

impl From<kira_svc_store::Error> for Error {
    fn from(error: kira_svc_store::Error) -> Self {
        Self::Store(error)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error)
    }
}

impl From<FileError> for Error {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

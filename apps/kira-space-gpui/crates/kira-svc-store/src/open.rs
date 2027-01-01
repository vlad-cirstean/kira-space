//! Opening a database file: its stored version first, then the connection and its pragmas.

use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension as _};

use crate::error::Error;
use crate::sql;

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// The WAL reaches this between automatic checkpoints, so an ordinary one is never truncated.
const JOURNAL_SIZE_LIMIT: i64 = 4 << 20;

/// The version a database holds, 0 for one without; `None` when there is no file. Sets no pragma
/// that changes the file, so a refused one stays as it was.
pub fn stored_version(path: &Path) -> Result<Option<i64>, Error> {
    if !path.exists() {
        return Ok(None);
    }
    let conn = open_plain(path)?;
    let read = |source| Error::Version {
        what: "read",
        source,
    };
    let table = conn
        .query_row(sql::HAS_VERSION, [], |_| Ok(()))
        .optional()
        .map_err(read)?;
    if table.is_none() {
        return Ok(Some(0));
    }
    let version = conn
        .query_row(sql::READ_VERSION, [], |row| row.get(0))
        .optional()
        .map_err(read)?;
    Ok(Some(version.unwrap_or(0)))
}

/// Opens or creates the file, sets the pragmas and mode 0600, which the WAL files follow. The
/// folder must exist. Every pragma is set by hand: the bundled build has its own defaults.
pub fn connect(path: &Path) -> Result<Connection, Error> {
    let open = |source| Error::Open {
        path: path.to_owned(),
        source,
    };
    let new = !path.exists();
    let conn = Connection::open(path).map_err(open)?;
    conn.busy_timeout(BUSY_TIMEOUT).map_err(open)?;
    // Only a file made now, and before anything writes its header.
    if new {
        conn.pragma_update(None, "auto_vacuum", "INCREMENTAL")
            .map_err(open)?;
    }
    conn.pragma_update(None, "foreign_keys", true)
        .map_err(open)?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(open)?;
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(open)?;
    conn.pragma_update(None, "journal_size_limit", JOURNAL_SIZE_LIMIT)
        .map_err(open)?;
    set_mode(path, 0o600).map_err(|source| Error::Chmod {
        path: path.to_owned(),
        source,
    })?;
    Ok(conn)
}

/// The one call that sets a mode: the file guard lists this file for it.
pub(crate) fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

/// A connection that sets nothing on the file: the source of a copy that is not upgraded, or the
/// copy's target.
pub(crate) fn open_plain(path: &Path) -> Result<Connection, Error> {
    let open = |source| Error::Open {
        path: path.to_owned(),
        source,
    };
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).map_err(open)?;
    conn.busy_timeout(BUSY_TIMEOUT).map_err(open)?;
    Ok(conn)
}

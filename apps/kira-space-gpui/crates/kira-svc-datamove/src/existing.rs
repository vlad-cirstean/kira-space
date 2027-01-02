//! What to do with a `data.db` already there while the rows are still `kira.db`'s. It is never
//! overwritten, and only a file without a row is deleted.

use std::path::Path;

use kira_files::Service;
use kira_svc_store::{Connection, FOLDER_TIME, connect, stored_version};

use crate::error::Error;
use crate::tables::{self, Table};
use crate::{DATA, DATA_SHM, DATA_WAL, attach, compare, detach, drop_connection, sql};

/// The database goes first: what a kill then leaves alone is a WAL, which no next start opens.
const FILES: [&str; 3] = [DATA, DATA_WAL, DATA_SHM];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found {
    /// Nothing is in the way.
    Copy,
    /// Our finished copy, now attached.
    Ours,
}

enum Judged {
    Empty,
    Ours,
    Other,
}

pub(crate) fn settle(
    kira: &Connection,
    files: &Service,
    home: &Path,
    now: jiff::Timestamp,
    tables: &[Table],
) -> Result<Found, Error> {
    if !files.exists(&home.join(DATA))? {
        // A WAL without its database would be replayed into the copy.
        aside(files, home, now)?;
        return Ok(Found::Copy);
    }
    match judge(kira, &home.join(DATA), tables) {
        Ok(Judged::Ours) => return Ok(Found::Ours),
        Ok(Judged::Empty) => {
            for name in FILES {
                files.remove(&home.join(name))?;
            }
        }
        Ok(Judged::Other) => aside(files, home, now)?,
        Err(error) if error.disk_full() => return Err(error),
        // Unreadable, or not our shape.
        Err(error) => {
            tracing::warn!(scope = "storage", %error, "data.db cannot be used");
            aside(files, home, now)?;
        }
    }
    Ok(Found::Copy)
}

fn judge(kira: &Connection, data: &Path, tables: &[Table]) -> Result<Judged, Error> {
    // Looked at first without a pragma set, so that a newer file stays as it is.
    let version = stored_version(data)?.unwrap_or(0);
    if version > 1 {
        return Ok(Judged::Other);
    }
    // Closing this connection folds a WAL left behind into the file.
    if !holds_rows(data)? {
        return Ok(Judged::Empty);
    }
    if version == 0 {
        return Ok(Judged::Other);
    }
    attach(kira, data)?;
    let equal = tables
        .iter()
        .try_for_each(|table| tables::same_columns(kira, table, "moved"))
        .and_then(|()| compare::files(kira, tables));
    match equal {
        Ok(()) => Ok(Judged::Ours),
        Err(error) => {
            detach(kira)?;
            match error {
                Error::Differs { .. } | Error::Columns { .. } => Ok(Judged::Other),
                other => Err(other),
            }
        }
    }
}

fn holds_rows(data: &Path) -> Result<bool, Error> {
    let conn = connect(data)?;
    let found = {
        let mut list = conn.prepare(sql::FILE_TABLES)?;
        let names = list
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut found = false;
        for name in names {
            found |= conn.query_row(&sql::has_rows(&name), [], |row| row.get::<_, bool>(0))?;
        }
        found
    };
    drop_connection(conn)?;
    Ok(found)
}

/// Moves what is there of `data.db` into a folder of its own under `backups/`, which no pruning
/// touches. Every file is copied before the first is removed, so a kill leaves the database and
/// its WAL together in one place: here, or complete in that folder.
fn aside(files: &Service, home: &Path, now: jiff::Timestamp) -> Result<(), Error> {
    let mut present = Vec::new();
    for name in FILES {
        if files.exists(&home.join(name))? {
            present.push(name);
        }
    }
    if present.is_empty() {
        return Ok(());
    }
    let backups = home.join("backups");
    let stamp = format!("data-{}", now.strftime(FOLDER_TIME));
    let mut folder = backups.join(&stamp);
    let mut taken = 1;
    while files.exists(&folder)? {
        taken += 1;
        folder = backups.join(format!("{stamp}-{taken}"));
    }
    files.mkdir_all(&folder)?;
    for name in &present {
        if let Err(error) = files.copy(&home.join(name), files, &folder.join(name)) {
            // The originals are all still there. A part left behind would take the room each
            // further start needs.
            if let Err(left) = files.remove_all(&folder) {
                tracing::warn!(scope = "storage", error = %left, "partial folder left");
            }
            return Err(error.into());
        }
    }
    for name in present {
        files.remove(&home.join(name))?;
    }
    tracing::warn!(
        scope = "storage",
        folder = %folder.display(),
        "data.db did not match kira.db and was moved aside"
    );
    Ok(())
}

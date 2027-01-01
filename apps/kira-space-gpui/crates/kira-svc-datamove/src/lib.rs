//! The one-time move of the block's rows from `kira.db` into `data.db`.
//!
//! The version of `kira.db` says who owns the rows: below [`BLOCK_VERSION`] it is `kira.db`, from
//! there on `data.db`. No row leaves `kira.db` before its copy is on disk and compared.

#![forbid(unsafe_code)]

mod compare;
mod copy;
mod error;
mod existing;
mod remove;
mod sql;
mod tables;

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use backon::{BlockingRetryable as _, ConstantBuilder};
use kira_files::lock::{self, FileLock};
use kira_files::{RenameOptions, Service};
use kira_svc_store::{Connection, Transaction, connect, migrate, steps::Step, stored_version};

pub use error::Error;
use tables::Table;

/// The step of `kira.db` that drops the block's tables.
pub const BLOCK_VERSION: i64 = 156;

const DATA: &str = "data.db";
const DATA_WAL: &str = "data.db-wal";
const DATA_SHM: &str = "data.db-shm";
const NEW: &str = "data.db.new";
const NEW_FILES: [&str; 3] = [NEW, "data.db.new-wal", "data.db.new-shm"];
const LOCK: &str = "data.lock";
const LOCK_WAIT: Duration = Duration::from_millis(100);
const LOCK_TRIES: usize = 50;

/// The one source of the schema, shared with the program that owns the file.
const BASELINE: &[Step] = &[Step {
    version: 1,
    name: "data_baseline",
    sql: include_str!(
        "../../../../kira-space/internal/datastore/migrations/0001_data_baseline.sql"
    ),
}];

/// What was reached, for tests that stop a run there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    /// The temp file holds the rows and is not compared yet.
    Copied,
    /// `data.db` is complete, compared and in place.
    Compared,
}

/// What `prepare` left behind: `data.db` attached, and the home's data lock held.
struct Prepared {
    tables: Vec<Table>,
    _lock: FileLock,
}

/// One move, in three stages, because SQLite refuses `ATTACH` and a change of `foreign_keys`
/// inside a transaction.
pub struct BlockMove<'a> {
    home: &'a Path,
    now: jiff::Timestamp,
    after: &'a dyn Fn(Point),
    files: Service,
    prepared: Option<Prepared>,
    /// Makes the copy run out of room.
    #[cfg(test)]
    page_cap: Option<u32>,
}

impl<'a> BlockMove<'a> {
    pub fn new(home: &'a Path, now: jiff::Timestamp, after: &'a dyn Fn(Point)) -> Self {
        Self {
            home,
            now,
            after,
            files: Service::host_private(),
            prepared: None,
            #[cfg(test)]
            page_cap: None,
        }
    }

    /// Before the step, outside a transaction. Ends with a complete, compared `data.db` attached
    /// as `moved`. Once the rows are `data.db`'s it only puts the commit that moved them on disk:
    /// a run killed before [`BlockMove::finish`] left that to the next start.
    pub fn prepare(&mut self, kira: &Connection) -> Result<(), Error> {
        let version = stored_version(&self.home.join("kira.db"))?.unwrap_or(0);
        if version >= BLOCK_VERSION {
            checkpoint(kira)?;
            if !self.files.exists(&self.path(DATA))? {
                tracing::warn!(
                    scope = "storage",
                    "data.db is missing; the program makes a new one"
                );
            }
            return Ok(());
        }
        let lock = self.lock()?;
        let keys = foreign_keys(kira)?;
        set_foreign_keys(kira, false)?;
        let built = self.build(kira);
        if built.is_err() {
            self.clean_up(kira);
        }
        let restored = set_foreign_keys(kira, keys);
        let tables = built?;
        restored?;
        self.prepared = Some(Prepared {
            tables,
            _lock: lock,
        });
        Ok(())
    }

    /// Inside the step's transaction, before its SQL. Deletes only rows equal in `moved`.
    pub fn remove(&self, tx: &Transaction<'_>) -> Result<(), Error> {
        let prepared = self.prepared.as_ref().ok_or(Error::NotPrepared)?;
        // With them on, deleting a connection takes the user's tabs with it.
        if foreign_keys(tx)? {
            return Err(Error::ForeignKeysOn);
        }
        remove::rows(tx, &prepared.tables)
    }

    /// After the commit: empties the WAL of `kira.db`, detaches, lets go of `data.lock`.
    pub fn finish(&mut self, kira: &Connection) -> Result<(), Error> {
        if self.prepared.is_none() {
            return Ok(());
        }
        checkpoint(kira)?;
        kira.execute_batch(sql::DETACH)?;
        self.prepared = None;
        Ok(())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.join(name)
    }

    /// The lock the data program holds while it runs; it may still be going away.
    fn lock(&self) -> Result<FileLock, Error> {
        let path = self.path(LOCK);
        let take = || match lock::try_lock(&path) {
            Ok(Some(held)) => Ok(held),
            Ok(None) => Err(Error::Held),
            Err(error) => Err(Error::Io(error)),
        };
        take.retry(
            ConstantBuilder::default()
                .with_delay(LOCK_WAIT)
                .with_max_times(LOCK_TRIES),
        )
        .when(|error| matches!(error, Error::Held))
        .call()
    }

    fn build(&self, kira: &Connection) -> Result<Vec<Table>, Error> {
        self.remove_new()?;
        let new = self.path(NEW);
        drop_connection(connect_baseline(&new)?)?;
        attach(kira, &new)?;
        // The list comes from the new file, never from a `data.db` found there.
        let tables = tables::read(kira)?;
        detach(kira)?;
        tables::warn_unknown(kira, &tables)?;

        let found = existing::settle(kira, &self.files, self.home, self.now, &tables)?;
        if found == existing::Found::Ours {
            self.remove_new()?;
            return Ok(tables);
        }
        self.copy(kira, &new, &tables)?;
        Ok(tables)
    }

    fn copy(&self, kira: &Connection, new: &Path, tables: &[Table]) -> Result<(), Error> {
        attach(kira, new)?;
        #[cfg(test)]
        if let Some(pages) = self.page_cap {
            kira.execute_batch(&format!("PRAGMA moved.max_page_count = {pages}"))?;
        }
        copy::rows(kira, tables)?;
        (self.after)(Point::Copied);
        compare::files(kira, tables)?;
        detach(kira)?;
        self.seal(new)?;
        // SQLite would replay a stray one into the new file.
        for name in [DATA_WAL, DATA_SHM] {
            if self.files.exists(&self.path(name))? {
                return Err(Error::StrayFile { name });
            }
        }
        let keep = RenameOptions { no_replace: true };
        self.files.rename(new, &self.path(DATA), keep)?;
        (self.after)(Point::Compared);
        attach(kira, &self.path(DATA))
    }

    /// Leaves the temp file whole in itself, and on disk.
    fn seal(&self, new: &Path) -> Result<(), Error> {
        let conn = connect(new)?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        let mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
        if mode != "delete" {
            return Err(Error::Io(io::Error::other("data.db.new stays in WAL mode")));
        }
        drop_connection(conn)?;
        for name in &NEW_FILES[1..] {
            if self.files.exists(&self.path(name))? {
                return Err(Error::StrayFile { name });
            }
        }
        let (file, _) = self.files.open(new)?;
        file.sync_all().map_err(Error::Io)
    }

    fn remove_new(&self) -> Result<(), Error> {
        for name in NEW_FILES {
            self.files.remove(&self.path(name))?;
        }
        Ok(())
    }

    /// After a failure: `kira.db` is unchanged, and the next start begins again.
    fn clean_up(&self, kira: &Connection) {
        // Nothing to detach is the usual case.
        if let Err(error) = detach(kira) {
            tracing::debug!(scope = "storage", %error, "no moved database to detach");
        }
        if let Err(error) = self.remove_new() {
            tracing::warn!(scope = "storage", %error, "temp data file left");
        }
    }
}

/// A new, empty `data.db` schema at `path`.
fn connect_baseline(path: &Path) -> Result<Connection, Error> {
    let mut conn = connect(path)?;
    migrate(&mut conn, BASELINE, &|_| {})?;
    Ok(conn)
}

fn drop_connection(conn: Connection) -> Result<(), Error> {
    conn.close().map_err(|(_, error)| Error::Sql(error))
}

pub(crate) fn attach(kira: &Connection, path: &Path) -> Result<(), Error> {
    let name = path
        .to_str()
        .ok_or_else(|| Error::Io(io::Error::from(io::ErrorKind::InvalidFilename)))?;
    kira.execute(sql::ATTACH, [name])?;
    Ok(())
}

pub(crate) fn detach(kira: &Connection) -> Result<(), Error> {
    kira.execute_batch(sql::DETACH)?;
    Ok(())
}

/// A commit is not synced, so without this a power cut could bring the old version back after the
/// program changed `data.db`.
fn checkpoint(kira: &Connection) -> Result<(), Error> {
    let busy: i64 = kira.query_row(sql::CHECKPOINT, [], |row| row.get(0))?;
    if busy != 0 {
        return Err(Error::Checkpoint);
    }
    Ok(())
}

fn foreign_keys(conn: &Connection) -> Result<bool, Error> {
    Ok(conn.query_row(sql::FOREIGN_KEYS, [], |row| row.get(0))?)
}

fn set_foreign_keys(conn: &Connection, on: bool) -> Result<(), Error> {
    conn.pragma_update(None, "foreign_keys", on)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use kira_svc_store::{steps, testkit};

    use super::*;

    fn before_the_step() -> Vec<Step> {
        steps::KIRA
            .iter()
            .filter(|step| step.version < BLOCK_VERSION)
            .copied()
            .collect()
    }

    /// Rows of every table of `kira.db`.
    fn counts(kira: &Connection) -> Vec<(String, i64)> {
        let mut list = kira
            .prepare(
                "SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table' \
                 ORDER BY name",
            )
            .unwrap();
        let names = list.query_map([], |row| row.get::<_, String>(0)).unwrap();
        names
            .map(|name| {
                let name = name.unwrap();
                let sql = format!("SELECT count(*) FROM \"{name}\"");
                let rows = kira.query_row(&sql, [], |row| row.get(0)).unwrap();
                (name, rows)
            })
            .collect()
    }

    #[test]
    fn the_statements_prepare() {
        let kira = testkit::fresh(&before_the_step()).unwrap();
        let home = tempfile::tempdir().unwrap();
        let new = home.path().join(NEW);
        drop_connection(connect_baseline(&new).unwrap()).unwrap();
        attach(&kira, &new).unwrap();
        let tables = tables::read(&kira).unwrap();
        for sql in sql::ALL {
            kira.prepare(sql).unwrap();
        }
        for table in &tables {
            for sql in [
                sql::copy(table),
                sql::differing(table),
                sql::extra(table),
                sql::remove(table),
                sql::has_rows(&table.quoted),
            ] {
                kira.prepare(&sql).unwrap();
            }
            if let Some(split) = table.split {
                kira.prepare(&sql::count_unknown(table, split)).unwrap();
            }
        }
    }

    #[test]
    fn a_full_disk_leaves_the_rows_and_no_temp_file() {
        let home = tempfile::tempdir().unwrap();
        let mut kira = connect(&home.path().join("kira.db")).unwrap();
        migrate(&mut kira, &before_the_step(), &|_| {}).unwrap();
        set_foreign_keys(&kira, false).unwrap();
        kira.execute_batch(include_str!("../tests/testdata/seed.sql"))
            .unwrap();
        // More than the empty file's free pages hold.
        kira.execute_batch(
            "UPDATE config_last_valid SET value_json = json_quote(hex(zeroblob(1 << 20))) \
             WHERE folder = 'environments'",
        )
        .unwrap();
        set_foreign_keys(&kira, true).unwrap();
        let before = counts(&kira);

        let after = |_| {};
        let mut mover = BlockMove::new(home.path(), jiff::Timestamp::UNIX_EPOCH, &after);
        mover.page_cap = Some(1);
        let error = mover.prepare(&kira).unwrap_err();

        assert!(error.disk_full(), "{error}");
        assert_eq!(counts(&kira), before);
        assert!(foreign_keys(&kira).unwrap());
        for name in NEW_FILES.into_iter().chain([DATA]) {
            assert!(!home.path().join(name).exists(), "{name}");
        }
    }
}

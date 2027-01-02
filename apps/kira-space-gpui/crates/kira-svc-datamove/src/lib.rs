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

use kira_files::lock::FileLock;
use kira_files::{RenameOptions, Service};
use kira_svc_store::{
    Connection, StageError, Stages, Transaction, connect, lock_data, migrate, steps::Step,
    stored_version,
};

pub use error::Error;
/// The step of `kira.db` that drops the block's tables.
pub use kira_svc_store::steps::BLOCK_VERSION;
use tables::Table;

const DATA: &str = "data.db";
const DATA_WAL: &str = "data.db-wal";
const DATA_SHM: &str = "data.db-shm";
const KIRA_WAL: &str = "kira.db-wal";
/// Each, once on, makes a commit or a checkpoint reach the disk itself; the last two matter on
/// macOS, where a plain sync stops at the drive's cache.
const DURABLE: [(&str, i64); 3] = [
    ("synchronous", 2),
    ("fullfsync", 1),
    ("checkpoint_fullfsync", 1),
];
const NEW: &str = "data.db.new";
const NEW_FILES: [&str; 3] = [NEW, "data.db.new-wal", "data.db.new-shm"];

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
    /// The values [`DURABLE`] replaced.
    restore: [i64; 3],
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
    data_missing: bool,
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
            data_missing: false,
            #[cfg(test)]
            page_cap: None,
        }
    }

    /// Before the step, outside a transaction. Ends with a complete, compared `data.db` attached
    /// as `moved`, and with commits synced until [`BlockMove::finish`]. Once the rows are
    /// `data.db`'s it only makes sure the commit that moved them is on disk: a run killed during
    /// that commit may have left it in the system's cache.
    pub fn prepare(&mut self, kira: &Connection) -> Result<(), Error> {
        let version = stored_version(&self.home.join("kira.db"))?.unwrap_or(0);
        if version >= BLOCK_VERSION {
            self.sync_commit(kira)?;
            if !self.files.exists(&self.path(DATA))? {
                self.data_missing = true;
                tracing::warn!(
                    scope = "storage",
                    "data.db is missing; the program makes a new one"
                );
            }
            return Ok(());
        }
        let lock = lock_data(self.home)
            .map_err(Error::Io)?
            .ok_or(Error::Held)?;
        let keys = foreign_keys(kira)?;
        set_foreign_keys(kira, false)?;
        let built = self.build(kira);
        if built.is_err() {
            self.clean_up(kira);
        }
        let restored = set_foreign_keys(kira, keys);
        let tables = built?;
        restored?;
        let restore = durable(kira)?;
        self.prepared = Some(Prepared {
            tables,
            restore,
            _lock: lock,
        });
        Ok(())
    }

    /// Whether the rows had moved and `data.db` was not there when [`BlockMove::prepare`] ran.
    pub fn data_was_missing(&self) -> bool {
        self.data_missing
    }

    /// Syncs the WAL of `kira.db` itself, which no reader can hold up, unlike a checkpoint.
    fn sync_commit(&self, kira: &Connection) -> Result<(), Error> {
        let wal = self.path(KIRA_WAL);
        if self.files.exists(&wal)? {
            let (file, _) = self.files.open(&wal)?;
            file.sync_all().map_err(Error::Io)?;
        }
        let restore = durable(kira)?;
        checkpoint(kira);
        set_pragmas(kira, restore)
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

    /// After the commit, which is on disk already: empties the WAL of `kira.db` when no reader
    /// is in the way, detaches, lets go of `data.lock`.
    pub fn finish(&mut self, kira: &Connection) -> Result<(), Error> {
        let Some(prepared) = self.prepared.as_ref() else {
            return Ok(());
        };
        checkpoint(kira);
        set_pragmas(kira, prepared.restore)?;
        kira.execute_batch(sql::DETACH)?;
        self.prepared = None;
        Ok(())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.join(name)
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

impl Stages for BlockMove<'_> {
    fn version(&self) -> i64 {
        BLOCK_VERSION
    }

    fn before(&mut self, kira: &Connection) -> Result<(), StageError> {
        self.prepare(kira).map_err(staged)
    }

    fn within(&mut self, tx: &Transaction<'_>) -> Result<(), StageError> {
        self.remove(tx).map_err(staged)
    }

    fn after(&mut self, kira: &Connection) -> Result<(), StageError> {
        self.finish(kira).map_err(staged)
    }
}

fn staged(error: Error) -> StageError {
    StageError {
        disk_full: error.disk_full(),
        source: Box::new(error),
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

/// Sets [`DURABLE`] and gives the values it replaced.
fn durable(kira: &Connection) -> Result<[i64; 3], Error> {
    let mut before = [0; 3];
    for (value, (name, _)) in before.iter_mut().zip(DURABLE) {
        *value = kira.pragma_query_value(None, name, |row| row.get(0))?;
    }
    set_pragmas(kira, DURABLE.map(|(_, value)| value))?;
    Ok(before)
}

fn set_pragmas(kira: &Connection, values: [i64; 3]) -> Result<(), Error> {
    for ((name, _), value) in DURABLE.iter().zip(values) {
        kira.pragma_update(None, name, value)?;
    }
    Ok(())
}

/// Best effort and without waiting: another program reading `kira.db` must not stop a start, and
/// nothing rests on this.
fn checkpoint(kira: &Connection) {
    let tried = || -> Result<i64, rusqlite::Error> {
        let wait: i64 = kira.pragma_query_value(None, "busy_timeout", |row| row.get(0))?;
        kira.busy_timeout(Duration::ZERO)?;
        let busy = kira.query_row(sql::CHECKPOINT, [], |row| row.get(0));
        kira.busy_timeout(Duration::from_millis(wait.unsigned_abs()))?;
        busy
    };
    match tried() {
        Ok(0) => {}
        Ok(_) => tracing::warn!(
            scope = "storage",
            "the WAL of kira.db is in use; left as it is"
        ),
        Err(error) => tracing::warn!(scope = "storage", %error, "kira.db not checkpointed"),
    }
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
                sql::has_selected(table),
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

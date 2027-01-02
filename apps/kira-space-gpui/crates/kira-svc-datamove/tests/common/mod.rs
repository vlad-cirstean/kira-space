//! A home before the step, the upgrade as the store will run it, and dumps of its rows. Table
//! names come from the files themselves.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};

use kira_svc_datamove::{BLOCK_VERSION, BlockMove, Point};
use kira_svc_store::{Connection, connect, migrate, steps, stored_version};
use tempfile::TempDir;

pub(crate) type Outcome = Result<(), Box<dyn Error>>;
/// Rows of each table: the key, then every column as its type and bytes.
pub(crate) type Rows = BTreeMap<String, Vec<String>>;

pub(crate) const SEED: &str = include_str!("../testdata/seed.sql");
pub(crate) const BASELINE: &str =
    include_str!("../../../../../kira-space/internal/datastore/migrations/0001_data_baseline.sql");

/// The step's own SQL.
pub(crate) fn step() -> &'static str {
    steps::KIRA
        .iter()
        .find(|step| step.version == BLOCK_VERSION)
        .map_or("", |step| step.sql)
}

pub(crate) fn before_the_step() -> Vec<steps::Step> {
    steps::KIRA
        .iter()
        .filter(|step| step.version < BLOCK_VERSION)
        .copied()
        .collect()
}

pub(crate) struct Home(TempDir);

impl Home {
    /// `kira.db` with every step below the move, and no row.
    pub(crate) fn empty() -> Result<Self, Box<dyn Error>> {
        let home = Self(tempfile::tempdir()?);
        let mut kira = connect(&home.path("kira.db"))?;
        migrate(&mut kira, &before_the_step(), &|_| {})?;
        Ok(home)
    }

    pub(crate) fn filled() -> Result<Self, Box<dyn Error>> {
        let home = Self::empty()?;
        home.run(SEED)?;
        Ok(home)
    }

    pub(crate) fn dir(&self) -> &Path {
        self.0.path()
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// Runs `sql` on `kira.db` with foreign keys off.
    pub(crate) fn run(&self, sql: &str) -> Outcome {
        let kira = connect(&self.path("kira.db"))?;
        kira.pragma_update(None, "foreign_keys", false)?;
        kira.execute_batch(sql)?;
        Ok(())
    }

    pub(crate) fn version(&self) -> Result<i64, Box<dyn Error>> {
        Ok(stored_version(&self.path("kira.db"))?.unwrap_or(0))
    }

    /// The folders `data.db` was moved aside into.
    pub(crate) fn asides(&self) -> Result<Vec<PathBuf>, Box<dyn Error>> {
        let backups = self.path("backups");
        if !backups.exists() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for entry in std::fs::read_dir(backups)? {
            found.push(entry?.path());
        }
        Ok(found)
    }

    pub(crate) fn dump(&self, name: &str) -> Result<Rows, Box<dyn Error>> {
        dump(&connect(&self.path(name))?)
    }

    /// The rows of both files, each table's together.
    pub(crate) fn both(&self) -> Result<Rows, Box<dyn Error>> {
        let mut rows = self.dump("kira.db")?;
        for (table, found) in self.dump("data.db")? {
            let all = rows.entry(table).or_default();
            all.extend(found);
            all.sort();
        }
        Ok(rows)
    }
}

pub(crate) fn tables(conn: &Connection) -> Result<Vec<String>, Box<dyn Error>> {
    let mut list = conn.prepare(
        "SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table' \
         AND name NOT LIKE 'sqlite%' AND name <> 'schema_version' ORDER BY name",
    )?;
    let names = list.query_map([], |row| row.get(0))?;
    Ok(names.collect::<Result<_, _>>()?)
}

pub(crate) fn dump(conn: &Connection) -> Result<Rows, Box<dyn Error>> {
    let mut all = Rows::new();
    for table in tables(conn)? {
        let mut columns = conn.prepare("SELECT name FROM pragma_table_xinfo(?1) ORDER BY name")?;
        let columns = columns
            .query_map([&table], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut parts: Vec<String> = columns
            .iter()
            .map(|c| format!("'{c}=' || typeof(\"{c}\") || ':' || hex(\"{c}\")"))
            .collect();
        let rowid: bool = conn.query_row(
            "SELECT NOT wr FROM pragma_table_list WHERE schema = 'main' AND name = ?1",
            [&table],
            |row| row.get(0),
        )?;
        if rowid {
            parts.insert(0, "'rowid=' || rowid".to_owned());
        }
        let sql = format!("SELECT {} FROM \"{table}\"", parts.join(" || ' ' || "));
        let mut statement = conn.prepare(&sql)?;
        let mut rows = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows.sort();
        all.insert(table, rows);
    }
    Ok(all)
}

/// The step as the store will run it: `remove` inside its transaction, before its SQL.
pub(crate) fn apply_step(
    kira: &Connection,
    mover: Option<&BlockMove<'_>>,
) -> Result<(), Box<dyn Error>> {
    kira.pragma_update(None, "foreign_keys", false)?;
    let tx = kira.unchecked_transaction()?;
    if let Some(mover) = mover {
        mover.remove(&tx)?;
    }
    tx.execute_batch(step())?;
    let orphans: i64 =
        tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })?;
    assert_eq!(orphans, 0);
    tx.execute("UPDATE schema_version SET version = ?1", [BLOCK_VERSION])?;
    tx.commit()?;
    kira.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

/// `kira.db` of `home` with the move prepared on it.
pub(crate) fn prepared(home: &Home) -> Result<(Connection, BlockMove<'_>), Box<dyn Error>> {
    let kira = connect(&home.path("kira.db"))?;
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), &|_| {});
    mover.prepare(&kira)?;
    Ok((kira, mover))
}

/// One start of the app.
pub(crate) fn upgrade(home: &Home, after: &dyn Fn(Point)) -> Outcome {
    let kira = connect(&home.path("kira.db"))?;
    let mut mover = BlockMove::new(home.dir(), jiff::Timestamp::now(), after);
    mover.prepare(&kira)?;
    if home.version()? < BLOCK_VERSION {
        apply_step(&kira, Some(&mover))?;
        mover.finish(&kira)?;
    }
    Ok(())
}

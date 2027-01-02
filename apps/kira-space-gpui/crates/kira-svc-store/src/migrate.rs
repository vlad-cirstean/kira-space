//! Runs pending steps in order, one transaction each, as Go's `sqlitex.Migrate`.

use rusqlite::{Connection, OptionalExtension as _, Transaction};

use crate::error::{Error, Part, StageError};
use crate::sql;
use crate::steps::Step;

/// A step whose first line is this runs with foreign keys off and is checked before its commit.
const FOREIGN_KEYS_OFF: &str = "-- kira:foreign-keys off";

/// Refuses a database from a newer build, and one below the baseline.
pub fn check_version(found: i64, steps: &[Step]) -> Result<(), Error> {
    let known = steps.iter().map(|step| step.version).max().unwrap_or(0);
    let baseline = steps.iter().map(|step| step.version).min().unwrap_or(0);
    if found > known {
        return Err(Error::TooNew { found, known });
    }
    if found > 0 && found < baseline {
        return Err(Error::TooOld { found, baseline });
    }
    Ok(())
}

/// Work a caller does around one step, in the same run: what SQL alone cannot do.
pub trait Stages {
    /// The step they belong to.
    fn version(&self) -> i64;
    /// Outside a transaction, before the step. Also on a database already past it, where a killed
    /// run may have left work.
    fn before(&mut self, conn: &Connection) -> Result<(), StageError>;
    /// Inside the step's transaction, before its SQL.
    fn within(&mut self, tx: &Transaction<'_>) -> Result<(), StageError>;
    /// After the commit.
    fn after(&mut self, conn: &Connection) -> Result<(), StageError>;
}

/// Applies the steps above the stored version. `steps` ascend. `after` is called once a step is
/// committed.
pub fn migrate(conn: &mut Connection, steps: &[Step], after: &dyn Fn(&Step)) -> Result<(), Error> {
    migrate_staged(conn, steps, after, None)
}

/// [`migrate`] with the stages of one step.
pub fn migrate_staged(
    conn: &mut Connection,
    steps: &[Step],
    after: &dyn Fn(&Step),
    mut stages: Option<&mut dyn Stages>,
) -> Result<(), Error> {
    let current = current_version(conn)?;
    check_version(current, steps)?;
    if let Some(stages) = stages.as_mut()
        && current >= stages.version()
    {
        let version = stages.version();
        let past = steps.iter().find(|step| step.version == version);
        let name = past.map_or("upgrade", |step| step.name);
        stages.before(conn).map_err(staged(name))?;
    }
    for step in steps.iter().filter(|step| step.version > current) {
        let mut around = match stages.as_mut() {
            Some(stages) if stages.version() == step.version => Some(stages),
            _ => None,
        };
        if let Some(stages) = around.as_mut() {
            stages.before(conn).map_err(staged(step.name))?;
        }
        let work = |tx: &Transaction<'_>| {
            if let Some(stages) = around.as_mut() {
                stages.within(tx).map_err(staged(step.name))?;
            }
            apply(tx, step)
        };
        let first = step.sql.lines().next().unwrap_or_default();
        if first.trim() == FOREIGN_KEYS_OFF {
            apply_without_foreign_keys(conn, step, work)?;
        } else {
            let tx = conn.transaction().map_err(fail(step, Part::Begin))?;
            let mut work = work;
            work(&tx)?;
            record(tx, step)?;
        }
        after(step);
        if let Some(stages) = around {
            stages.after(conn).map_err(staged(step.name))?;
        }
    }
    Ok(())
}

fn staged(name: &'static str) -> impl FnOnce(StageError) -> Error {
    move |source| Error::Stage { name, source }
}

fn fail(step: &Step, part: Part) -> impl FnOnce(rusqlite::Error) -> Error {
    let name = step.name;
    move |source| Error::Step { name, part, source }
}

fn current_version(conn: &Connection) -> Result<i64, Error> {
    let version = |what| move |source| Error::Version { what, source };
    conn.execute(sql::CREATE_VERSION, [])
        .map_err(version("create"))?;
    let found = conn
        .query_row(sql::READ_VERSION, [], |row| row.get(0))
        .optional()
        .map_err(version("read"))?;
    if let Some(found) = found {
        return Ok(found);
    }
    conn.execute(sql::SEED_VERSION, [])
        .map_err(version("seed"))?;
    Ok(0)
}

fn apply(tx: &Transaction<'_>, step: &Step) -> Result<(), Error> {
    tx.execute_batch(step.sql).map_err(fail(step, Part::Apply))
}

/// An error before this drops `tx`, which rolls it back.
fn record(tx: Transaction<'_>, step: &Step) -> Result<(), Error> {
    tx.execute(sql::SET_VERSION, [step.version])
        .map_err(fail(step, Part::Record))?;
    tx.commit().map_err(fail(step, Part::Commit))
}

fn apply_without_foreign_keys(
    conn: &mut Connection,
    step: &Step,
    mut work: impl FnMut(&Transaction<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    conn.pragma_update(None, "foreign_keys", false)
        .map_err(fail(step, Part::DisableForeignKeys))?;
    let done = conn
        .transaction()
        .map_err(fail(step, Part::Begin))
        .and_then(|tx| {
            work(&tx)?;
            check_foreign_keys(&tx, step)?;
            record(tx, step)
        });
    let enabled = conn
        .pragma_update(None, "foreign_keys", true)
        .map_err(fail(step, Part::EnableForeignKeys));
    done.and(enabled)
}

/// Fails on the first violation.
fn check_foreign_keys(tx: &Transaction<'_>, step: &Step) -> Result<(), Error> {
    let first = tx
        .query_row(sql::FOREIGN_KEY_CHECK, [], |row| {
            Ok(Error::Violation {
                name: step.name,
                table: row.get(0)?,
                rowid: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                parent: row.get(2)?,
            })
        })
        .optional()
        .map_err(fail(step, Part::CheckForeignKeys))?;
    first.map_or(Ok(()), Err)
}

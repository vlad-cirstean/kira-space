//! For tests of crates with tables: a fresh database, and the check of their statements.

use rusqlite::Connection;

use crate::error::Error;
use crate::migrate::migrate;
use crate::steps::{KIRA, Step};

/// A database in memory with every step of `steps` applied and foreign keys on.
pub fn fresh(steps: &[Step]) -> Result<Connection, Error> {
    let open = |source| Error::Open {
        path: ":memory:".into(),
        source,
    };
    let mut conn = Connection::open_in_memory().map_err(open)?;
    conn.pragma_update(None, "foreign_keys", true)
        .map_err(open)?;
    migrate(&mut conn, steps, &|_| {})?;
    Ok(conn)
}

/// Prepares every statement on a fresh `kira.db`, so a wrong name fails here.
pub fn check(statements: &[&str]) -> Result<(), Error> {
    let conn = fresh(KIRA)?;
    for sql in statements {
        conn.prepare(sql).map_err(|source| Error::Statement {
            sql: (*sql).to_owned(),
            source,
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statements_of_this_crate_prepare() {
        check(crate::sql::ALL).unwrap();
    }
}

//! The tables that move, read from the data file, and the rows of the shared ones that go with
//! them.

use rusqlite::Connection;

use crate::error::Error;
use crate::sql;

/// A table of both files: the rows whose `column` is in `moves` go, those in `stays` remain.
/// Any other value stays too.
pub(crate) struct Split {
    pub(crate) table: &'static str,
    pub(crate) column: &'static str,
    pub(crate) moves: &'static [&'static str],
    pub(crate) stays: &'static [&'static str],
}

const SPLITS: &[Split] = &[
    Split {
        table: "secret_values",
        column: "scope",
        moves: &["connection", "connection-uri", "variable"],
        stays: &["script-param", "agent-credential", "run-mask"],
    },
    Split {
        table: "config_last_valid",
        column: "folder",
        moves: &["api-collections", "environments"],
        stays: &["agent", "repos"],
    },
    Split {
        table: "runner_grants",
        column: "kind",
        moves: &["db"],
        stays: &["agent"],
    },
];

pub(crate) struct Column {
    pub(crate) name: String,
    pub(crate) quoted: String,
}

pub(crate) struct Table {
    pub(crate) name: String,
    pub(crate) quoted: String,
    /// Stored columns, generated ones left out.
    pub(crate) columns: Vec<Column>,
    /// The quoted primary key of a table without rowids; empty for the others, keyed by rowid.
    pub(crate) key: Vec<String>,
    pub(crate) split: Option<&'static Split>,
}

/// Reads the tables of the attached `moved`, whose columns `kira.db` must match.
pub(crate) fn read(conn: &Connection) -> Result<Vec<Table>, Error> {
    let mut list = conn.prepare(sql::TABLES)?;
    let found = list
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, bool>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut tables = Vec::with_capacity(found.len());
    for (name, quoted, without_rowid) in found {
        let columns = columns(conn, &name, "moved")?;
        let key = if without_rowid {
            let mut primary = conn.prepare_cached(sql::PRIMARY_KEY)?;
            primary
                .query_map([&name], |row| row.get(0))?
                .collect::<Result<_, _>>()?
        } else {
            Vec::new()
        };
        let split = SPLITS.iter().find(|split| split.table == name);
        let table = Table {
            name,
            quoted,
            columns,
            key,
            split,
        };
        same_columns(conn, &table, "main")?;
        tables.push(table);
    }
    Ok(tables)
}

fn columns(conn: &Connection, table: &str, schema: &str) -> Result<Vec<Column>, Error> {
    let mut list = conn.prepare_cached(sql::COLUMNS)?;
    let found = list.query_map([table, schema], |row| {
        Ok(Column {
            name: row.get(0)?,
            quoted: row.get(1)?,
        })
    })?;
    Ok(found.collect::<Result<_, _>>()?)
}

/// Both ways; a table `schema` lacks differs in its first column.
pub(crate) fn same_columns(conn: &Connection, table: &Table, schema: &str) -> Result<(), Error> {
    let theirs = columns(conn, &table.name, schema)?;
    let lacks = |columns: &[Column], name: &str| columns.iter().all(|column| column.name != name);
    let odd = table
        .columns
        .iter()
        .find(|column| lacks(&theirs, &column.name))
        .or_else(|| {
            theirs
                .iter()
                .find(|column| lacks(&table.columns, &column.name))
        });
    odd.map_or(Ok(()), |column| {
        Err(Error::Columns {
            table: table.name.clone(),
            column: column.name.clone(),
        })
    })
}

/// One warning per table with rows of a kind nobody knows. They stay in `kira.db`.
pub(crate) fn warn_unknown(conn: &Connection, tables: &[Table]) -> Result<(), Error> {
    for table in tables {
        let Some(split) = table.split else {
            continue;
        };
        let rows: i64 = conn.query_row(&sql::count_unknown(table, split), [], |row| row.get(0))?;
        if rows > 0 {
            tracing::warn!(
                scope = "storage",
                table = split.table,
                rows,
                "rows of an unknown kind stay in kira.db"
            );
        }
    }
    Ok(())
}

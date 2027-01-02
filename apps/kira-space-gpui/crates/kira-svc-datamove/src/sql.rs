//! Every statement. Names in the built ones were quoted by SQLite. `a` is the row of `kira.db`
//! (`main`), `b` its twin in the data file (`moved`).

use crate::tables::{Split, Table};

kira_svc_store::statements! {
    ATTACH = "ATTACH DATABASE ?1 AS moved";
    DETACH = "DETACH DATABASE moved";
    CHECKPOINT = "PRAGMA main.wal_checkpoint(TRUNCATE)";
    FOREIGN_KEYS = "PRAGMA foreign_keys";
    TABLES = "SELECT name, printf('\"%w\"', name), wr FROM pragma_table_list \
        WHERE schema = 'moved' AND type = 'table' AND name NOT LIKE 'sqlite%' \
        AND name <> 'schema_version' ORDER BY name";
    FILE_TABLES = "SELECT printf('\"%w\"', name) FROM pragma_table_list \
        WHERE schema = 'main' AND type IN ('table', 'virtual') AND name NOT LIKE 'sqlite%' \
        AND name <> 'schema_version'";
    COLUMNS = "SELECT name, printf('\"%w\"', name) FROM pragma_table_xinfo(?1, ?2) \
        WHERE hidden = 0 ORDER BY cid";
    PRIMARY_KEY = "SELECT printf('\"%w\"', name) FROM pragma_table_xinfo(?1, 'moved') \
        WHERE pk > 0 ORDER BY pk";
}

/// The check of the data file, where the violating row is all that is read.
pub(crate) const FOREIGN_KEY_CHECK: &str = "PRAGMA moved.foreign_key_check";

/// The rows of a table that move; `"1"` for a table that moves whole.
fn selected(table: &Table, alias: &str) -> String {
    let Some(split) = table.split else {
        return "1".to_owned();
    };
    format!(
        "{alias}.\"{}\" IN ({})",
        split.column,
        literals(split.moves)
    )
}

fn literals(values: &[&str]) -> String {
    let quoted: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
    quoted.join(", ")
}

fn key(table: &Table) -> Vec<&str> {
    if table.key.is_empty() {
        vec!["rowid"]
    } else {
        table.key.iter().map(String::as_str).collect()
    }
}

fn on_key(table: &Table) -> String {
    let terms: Vec<String> = key(table)
        .iter()
        .map(|column| format!("b.{column} = a.{column}"))
        .collect();
    terms.join(" AND ")
}

fn order(table: &Table, alias: &str) -> String {
    let terms: Vec<String> = key(table)
        .iter()
        .map(|column| format!("{alias}.{column}"))
        .collect();
    terms.join(", ")
}

/// The rowid that names a row in an error; no key value of the other tables is read out.
fn shown(table: &Table, alias: &str) -> String {
    if table.key.is_empty() {
        format!("{alias}.rowid")
    } else {
        "NULL".to_owned()
    }
}

/// Whether a stored column of the twins differs, never NULL.
fn unequal(column: &str) -> String {
    format!(
        "(a.{column} COLLATE BINARY IS NOT b.{column} OR typeof(a.{column}) <> typeof(b.{column}))"
    )
}

fn any_unequal(table: &Table) -> String {
    let terms: Vec<String> = table
        .columns
        .iter()
        .map(|column| unequal(&column.quoted))
        .collect();
    terms.join(" OR ")
}

pub(crate) fn copy(table: &Table) -> String {
    let names: Vec<&str> = table
        .columns
        .iter()
        .map(|column| column.quoted.as_str())
        .collect();
    let mut names = names.join(", ");
    if table.key.is_empty() {
        names = format!("rowid, {names}");
    }
    format!(
        "INSERT INTO moved.{t} ({names}) SELECT {names} FROM main.{t} AS a WHERE {} ORDER BY {}",
        selected(table, "a"),
        order(table, "a"),
        t = table.quoted,
    )
}

/// The first row of `kira.db` that moves and has no equal twin: its rowid, whether the twin is
/// missing, then one flag per column.
pub(crate) fn differing(table: &Table) -> String {
    let absent = format!("b.{} IS NULL", key(table)[0]);
    let flags: Vec<String> = table
        .columns
        .iter()
        .map(|column| unequal(&column.quoted))
        .collect();
    format!(
        "SELECT {}, {absent}, {} FROM main.{t} AS a LEFT JOIN moved.{t} AS b ON {} \
         WHERE {} AND ({absent} OR {}) ORDER BY {} LIMIT 1",
        shown(table, "a"),
        flags.join(", "),
        on_key(table),
        selected(table, "a"),
        any_unequal(table),
        order(table, "a"),
        t = table.quoted,
    )
}

/// The first row of the data file without a row of `kira.db` that moves.
pub(crate) fn extra(table: &Table) -> String {
    format!(
        "SELECT {} FROM moved.{t} AS b LEFT JOIN main.{t} AS a ON {} AND {} \
         WHERE a.{} IS NULL ORDER BY {} LIMIT 1",
        shown(table, "b"),
        on_key(table),
        selected(table, "a"),
        key(table)[0],
        order(table, "b"),
        t = table.quoted,
    )
}

pub(crate) fn remove(table: &Table) -> String {
    format!(
        "DELETE FROM main.{t} AS a WHERE {} AND EXISTS \
         (SELECT 1 FROM moved.{t} AS b WHERE {} AND NOT ({}))",
        selected(table, "a"),
        on_key(table),
        any_unequal(table),
        t = table.quoted,
    )
}

/// Whether a row that moves is still in `kira.db`.
pub(crate) fn has_selected(table: &Table) -> String {
    format!(
        "SELECT EXISTS (SELECT 1 FROM main.{} AS a WHERE {})",
        table.quoted,
        selected(table, "a")
    )
}

/// `quoted` is a table of the file opened alone.
pub(crate) fn has_rows(quoted: &str) -> String {
    format!("SELECT EXISTS (SELECT 1 FROM main.{quoted})")
}

pub(crate) fn count_unknown(table: &Table, split: &Split) -> String {
    let known: Vec<&str> = split.moves.iter().chain(split.stays).copied().collect();
    format!(
        "SELECT count(*) FROM main.{} WHERE \"{}\" NOT IN ({})",
        table.quoted,
        split.column,
        literals(&known)
    )
}

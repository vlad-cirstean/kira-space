//! Whether `kira.db` holds a value sealed with the storage key: a new key would make it unreadable.

use rusqlite::{Connection, OptionalExtension};

const HAS_TABLE: &str = "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1";

/// A table and its sealed column. A table this home never had holds nothing.
const SEALED: [(&str, &str); 4] = [
    (
        "secret_values",
        "SELECT EXISTS(SELECT 1 FROM secret_values WHERE value != '')",
    ),
    (
        "connections",
        "SELECT EXISTS(SELECT 1 FROM connections WHERE mask_correlation_key != '')",
    ),
    (
        "api_variable_history",
        "SELECT EXISTS(SELECT 1 FROM api_variable_history WHERE secret_value != '')",
    ),
    (
        "environment_variable_history",
        "SELECT EXISTS(SELECT 1 FROM environment_variable_history WHERE secret_value != '')",
    ),
];

/// A failed check counts as sealed, so doubt never makes a key.
pub fn holds_sealed(conn: &Connection) -> bool {
    SEALED.iter().any(|(table, sql)| {
        let found = conn
            .query_row(HAS_TABLE, [table], |_| Ok(()))
            .optional()
            .and_then(|present| match present {
                Some(()) => conn.query_row(sql, [], |row| row.get(0)),
                None => Ok(false),
            });
        found.unwrap_or(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLUMNS: [(&str, &str); 4] = [
        ("secret_values", "value"),
        ("connections", "mask_correlation_key"),
        ("api_variable_history", "secret_value"),
        ("environment_variable_history", "secret_value"),
    ];

    fn with(table: &str, column: &str, value: &str) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&format!("CREATE TABLE {table} ({column} TEXT)"))
            .unwrap();
        conn.execute(&format!("INSERT INTO {table} VALUES (?1)"), [value])
            .unwrap();
        conn
    }

    #[test]
    fn only_a_value_in_a_sealed_column_counts() {
        assert!(!holds_sealed(&Connection::open_in_memory().unwrap()));
        for (table, column) in COLUMNS {
            assert!(!holds_sealed(&with(table, column, "")), "{table}");
            assert!(holds_sealed(&with(table, column, "x")), "{table}");
        }
    }

    #[test]
    fn a_failed_check_counts_as_sealed() {
        assert!(holds_sealed(&with("secret_values", "other", "")));
    }
}

//! Whether `kira.db` holds a value sealed with the storage key: a new key would make it unreadable.

use rusqlite::{Connection, OptionalExtension};

const HAS_TABLE: &str = "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1";
const TABLE: &str = "secret_values";
const SEALED: &str = "SELECT EXISTS(SELECT 1 FROM secret_values WHERE value != '')";

/// A table this home never had holds nothing. A failed check counts as sealed, so doubt never
/// makes a key. The sealed values of `data.db` are the data program's to check.
pub fn holds_sealed(conn: &Connection) -> bool {
    let found = conn
        .query_row(HAS_TABLE, [TABLE], |_| Ok(()))
        .optional()
        .and_then(|present| match present {
            Some(()) => conn.query_row(SEALED, [], |row| row.get(0)),
            None => Ok(false),
        });
    found.unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(column: &str, value: &str) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&format!("CREATE TABLE secret_values ({column} TEXT)"))
            .unwrap();
        conn.execute("INSERT INTO secret_values VALUES (?1)", [value])
            .unwrap();
        conn
    }

    #[test]
    fn only_a_sealed_value_counts() {
        assert!(!holds_sealed(&Connection::open_in_memory().unwrap()));
        assert!(!holds_sealed(&with("value", "")));
        assert!(holds_sealed(&with("value", "x")));
    }

    #[test]
    fn a_failed_check_counts_as_sealed() {
        assert!(holds_sealed(&with("other", "")));
    }
}

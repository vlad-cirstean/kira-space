//! The statements of this crate, and the macro every crate's `sql.rs` declares its own with.

/// Declares each statement as a constant, and `ALL` for [`crate::testkit::check`].
#[macro_export]
macro_rules! statements {
    ($($(#[$meta:meta])* $name:ident = $sql:expr;)+) => {
        $($(#[$meta])* pub(crate) const $name: &str = $sql;)+
        #[cfg(test)]
        pub(crate) const ALL: &[&str] = &[$($name),+];
    };
}

crate::statements! {
    CREATE_VERSION = "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)";
    HAS_VERSION = "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'schema_version'";
    READ_VERSION = "SELECT version FROM schema_version LIMIT 1";
    SEED_VERSION = "INSERT INTO schema_version (version) VALUES (0)";
    SET_VERSION = "UPDATE schema_version SET version = ?";
    FOREIGN_KEY_CHECK = "PRAGMA foreign_key_check";
}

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
    AUTO_VACUUM = "PRAGMA auto_vacuum";
    FREE_PAGES = "PRAGMA freelist_count";
    PAGE_SIZE = "PRAGMA page_size";
    INCREMENTAL_VACUUM = "PRAGMA incremental_vacuum";
    LAST_VALID_ALL = "SELECT file, value_json FROM config_last_valid WHERE folder = ?1";
    LAST_VALID_RECORD = "INSERT INTO config_last_valid (folder, file, value_json, recorded_at) \
        VALUES (?1, ?2, ?3, ?4) ON CONFLICT (folder, file) \
        DO UPDATE SET value_json = excluded.value_json, recorded_at = excluded.recorded_at";
    TASK_IDS = "SELECT id FROM ade_tasks";
    LAST_VALID_FORGET = "DELETE FROM config_last_valid WHERE folder = ?1 AND file = ?2";
}

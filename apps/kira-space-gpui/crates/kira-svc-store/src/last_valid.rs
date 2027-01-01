//! The last good value of each config file, in `config_last_valid`.

use std::collections::HashMap;

use kira_config::{Projection, ProjectionError};
use rusqlite::{Connection, params};

use crate::db::Db;
use crate::sql;

/// One folder's rows. Its calls block, as the folder's own file work does.
pub struct LastValid {
    db: Db,
    folder: String,
}

impl LastValid {
    pub fn new(db: Db, folder: impl Into<String>) -> Self {
        Self {
            db,
            folder: folder.into(),
        }
    }
}

impl Projection for LastValid {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        self.db
            .blocking_read(|conn| rows(conn, &self.folder))
            .map_err(|e| format!("configfs: query last valid {}: {e}", self.folder).into())
    }

    fn record(&self, file: &str, value: &str, now: i64) -> Result<(), ProjectionError> {
        self.db
            .blocking_read(|conn| {
                conn.execute(
                    sql::LAST_VALID_RECORD,
                    params![self.folder, file, value, now],
                )
            })
            .map(|_| ())
            .map_err(|e| format!("configfs: record last valid {}/{file}: {e}", self.folder).into())
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        self.db
            .blocking_read(|conn| conn.execute(sql::LAST_VALID_FORGET, params![self.folder, file]))
            .map(|_| ())
            .map_err(|e| format!("configfs: forget last valid {}/{file}: {e}", self.folder).into())
    }
}

fn rows(conn: &Connection, folder: &str) -> Result<HashMap<String, String>, rusqlite::Error> {
    conn.prepare(sql::LAST_VALID_ALL)?
        .query_map([folder], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

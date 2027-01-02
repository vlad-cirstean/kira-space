//! [`GrantStore`] over the rows of kind `agent` in `runner_grants`.

use kira_base::token::Stored;
use kira_svc_store::Db;

use crate::grants::{GrantStore, Persisted, StoreError};
use crate::sql;

pub struct SqliteGrants {
    db: Db,
}

impl SqliteGrants {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// The rows of `session`, or of every session, oldest first.
    fn read(&self, session: Option<&str>) -> Result<Vec<Persisted>, StoreError> {
        let rows = self.db.blocking_read(|conn| {
            conn.prepare(sql::GRANT_LIST)?
                .query_map([session], |row| {
                    Ok(Persisted {
                        session: row.get(0)?,
                        stored: Stored {
                            hash: row.get(1)?,
                            salt: row.get(2)?,
                        },
                        grant: row.get::<_, String>(3)?.into_bytes(),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        });
        Ok(rows?)
    }
}

impl GrantStore for SqliteGrants {
    fn put(&self, row: Persisted) -> Result<(), StoreError> {
        let grant = String::from_utf8(row.grant)?;
        self.db
            .blocking_write(|tx| {
                let values = (&row.session, &row.stored.hash, &row.stored.salt, &grant);
                tx.execute(sql::GRANT_PUT, values)?;
                Ok(())
            })
            .map_err(|error| error.message)?;
        Ok(())
    }

    fn delete(&self, session: &str, hash: &[u8]) -> Result<(), StoreError> {
        self.db
            .blocking_write(|tx| {
                tx.execute(sql::GRANT_DELETE, (session, hash))?;
                Ok(())
            })
            .map_err(|error| error.message)?;
        Ok(())
    }

    fn list(&self, session: &str) -> Result<Vec<Persisted>, StoreError> {
        self.read(Some(session))
    }

    fn all(&self) -> Result<Vec<Persisted>, StoreError> {
        self.read(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_statement_prepares_against_the_schema() {
        kira_svc_store::testkit::check(sql::ALL).unwrap();
    }
}

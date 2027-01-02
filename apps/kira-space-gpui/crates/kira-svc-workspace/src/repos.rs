//! The list of imported repositories. No other crate names `code_repos`.

use std::fmt;

use kira_base::palette;
use kira_base::time::{iso_or_zero, ms_to_iso};
use kira_service::{Ctx, ServiceError, codes};
use kira_svc_store::Db;
use kira_wire::model::CodeRepo;
use rusqlite::{Connection, ErrorCode, OptionalExtension as _, Row, params};

use crate::sql;

#[derive(Debug)]
pub enum StoreError {
    /// The checkout is imported already: a concurrent import.
    Exists,
    /// No row with that id: removed in another window.
    NotFound,
    Other(ServiceError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exists => f.write_str("repos: code repo already exists"),
            Self::NotFound => f.write_str("code repo not found"),
            Self::Other(error) => f.write_str(&error.message),
        }
    }
}

impl From<ServiceError> for StoreError {
    fn from(error: ServiceError) -> Self {
        Self::Other(error)
    }
}

impl From<StoreError> for ServiceError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Other(error) => error,
            other => ServiceError::new(codes::INTERNAL, other.to_string()),
        }
    }
}

#[derive(Clone)]
pub struct RepoStore {
    db: Db,
}

fn failed(what: &str, id: &str, error: impl fmt::Display) -> ServiceError {
    ServiceError::new(codes::INTERNAL, format!("repos: {what} {id}: {error}"))
}

fn row(row: &Row<'_>) -> rusqlite::Result<CodeRepo> {
    Ok(CodeRepo {
        id: row.get(0)?,
        name: row.get(1)?,
        root: row.get(2)?,
        repo_id: row.get(3)?,
        sort_order: row.get(4)?,
        color: row.get(5)?,
        created_at: ms_to_iso(row.get(6)?),
        hidden: row.get::<_, i64>(7)? != 0,
    })
}

fn all(conn: &Connection) -> Result<Vec<CodeRepo>, ServiceError> {
    let mut statement = conn.prepare_cached(sql::LIST)?;
    let rows = statement.query_map([], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn one(conn: &Connection, id: &str) -> Result<Option<CodeRepo>, ServiceError> {
    let mut statement = conn.prepare_cached(sql::GET)?;
    Ok(statement.query_row([id], row).optional()?)
}

/// The identity fields no constraint of the table covers.
fn check(record: &CodeRepo) -> Result<(), ServiceError> {
    let id = &record.id;
    let missing = [
        ("id", id),
        ("name", &record.name),
        ("root", &record.root),
        ("repoId", &record.repo_id),
    ]
    .into_iter()
    .find(|(_, value)| value.is_empty());
    let why = match missing {
        Some((field, _)) => format!("{field} is required"),
        None if !palette::valid(&record.color) => format!("invalid colour {:?}", record.color),
        None => return Ok(()),
    };
    Err(failed("insert code repo", id, why))
}

impl RepoStore {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// By position, then name.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub async fn list(&self, ctx: &Ctx) -> Result<Vec<CodeRepo>, StoreError> {
        Ok(self.db.read(ctx, all).await?)
    }

    /// # Errors
    ///
    /// When the database cannot be read.
    pub async fn get(&self, ctx: &Ctx, id: &str) -> Result<Option<CodeRepo>, StoreError> {
        let id = id.to_owned();
        Ok(self.db.read(ctx, move |conn| one(conn, &id)).await?)
    }

    /// Stores `record` after the last one. An empty colour is the one of its position.
    ///
    /// # Errors
    ///
    /// [`StoreError::Exists`] for a `repo_id` already stored, and when a field is not valid.
    pub async fn create(&self, ctx: &Ctx, record: CodeRepo) -> Result<CodeRepo, StoreError> {
        let made = self.db.write(ctx, move |tx| {
            let mut record = record;
            record.sort_order = tx.query_row(sql::NEXT_ORDER, [], |row| row.get(0))?;
            if record.color.is_empty() {
                record.color = palette::auto_repo_color(record.sort_order).to_owned();
            }
            check(&record)?;
            let inserted = tx.execute(
                sql::INSERT,
                params![
                    record.id,
                    record.name,
                    record.root,
                    record.repo_id,
                    record.sort_order,
                    record.color,
                    iso_or_zero(&record.created_at),
                    i64::from(record.hidden),
                ],
            );
            match inserted {
                Ok(_) => Ok(Some(record)),
                Err(rusqlite::Error::SqliteFailure(error, Some(text)))
                    if error.code == ErrorCode::ConstraintViolation && text.contains("UNIQUE") =>
                {
                    Ok(None)
                }
                Err(error) => Err(failed("insert code repo", &record.id, error)),
            }
        });
        made.await?.ok_or(StoreError::Exists)
    }

    async fn update(
        &self,
        ctx: &Ctx,
        statement: &'static str,
        id: String,
        value: impl rusqlite::ToSql + Send + 'static,
    ) -> Result<CodeRepo, StoreError> {
        let changed = self.db.write(ctx, move |tx| {
            tx.execute(statement, params![id, value])?;
            one(tx, &id)
        });
        changed.await?.ok_or(StoreError::NotFound)
    }

    /// The label only: root and `repo_id` are the checkout's own identity.
    ///
    /// # Errors
    ///
    /// For an empty name, and [`StoreError::NotFound`].
    pub async fn rename(&self, ctx: &Ctx, id: &str, name: &str) -> Result<CodeRepo, StoreError> {
        if name.is_empty() {
            return Err(failed("rename code repo", id, "name is required").into());
        }
        self.update(ctx, sql::RENAME, id.to_owned(), name.to_owned())
            .await
    }

    /// # Errors
    ///
    /// For a colour outside the palette, and [`StoreError::NotFound`].
    pub async fn set_color(
        &self,
        ctx: &Ctx,
        id: &str,
        color: &str,
    ) -> Result<CodeRepo, StoreError> {
        if !palette::valid(color) {
            let why = format!("invalid colour {color:?}");
            return Err(failed("set colour of code repo", id, why).into());
        }
        self.update(ctx, sql::SET_COLOR, id.to_owned(), color.to_owned())
            .await
    }

    /// Raises `hidden_rev`.
    ///
    /// # Errors
    ///
    /// [`StoreError::NotFound`].
    pub async fn set_hidden(
        &self,
        ctx: &Ctx,
        id: &str,
        hidden: bool,
    ) -> Result<CodeRepo, StoreError> {
        self.update(ctx, sql::SET_HIDDEN, id.to_owned(), i64::from(hidden))
            .await
    }

    /// Rewrites the positions, dense, in the order of `ids`. Unknown ids are dropped, missing
    /// ones keep their order at the end.
    ///
    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn reorder(&self, ctx: &Ctx, ids: Vec<String>) -> Result<Vec<CodeRepo>, StoreError> {
        let listed = self.db.write(ctx, move |tx| {
            let mut left = {
                let mut statement = tx.prepare_cached(sql::IDS)?;
                let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            let mut ordered = Vec::with_capacity(left.len());
            for id in ids {
                if let Some(at) = left.iter().position(|known| *known == id) {
                    ordered.push(left.remove(at));
                }
            }
            ordered.append(&mut left);
            let mut set = tx.prepare_cached(sql::SET_ORDER)?;
            for (position, id) in (0_i64..).zip(&ordered) {
                set.execute(params![id, position])?;
            }
            all(tx)
        });
        Ok(listed.await?)
    }

    /// # Errors
    ///
    /// When the database cannot be written.
    pub async fn remove(&self, ctx: &Ctx, id: &str) -> Result<(), StoreError> {
        let id = id.to_owned();
        let removed = self.db.write(ctx, move |tx| {
            tx.execute(sql::DELETE, [&id])
                .map_err(|error| failed("remove code repo", &id, error))?;
            Ok(())
        });
        Ok(removed.await?)
    }
}

#[cfg(test)]
mod tests {
    use kira_service::testkit::{start, wait};
    use kira_svc_store::{steps, testkit};

    use super::*;

    fn record(id: &str) -> CodeRepo {
        CodeRepo {
            id: id.to_owned(),
            name: id.to_owned(),
            root: format!("/{id}"),
            repo_id: format!("r{id}"),
            ..CodeRepo::default()
        }
    }

    fn order(list: &[CodeRepo]) -> Vec<&str> {
        list.iter().map(|repo| repo.id.as_str()).collect()
    }

    #[test]
    fn reorder_keeps_positions_dense() {
        let (_backend, ctx) = start(Vec::new()).expect("backend");
        let store = RepoStore::new(Db::new(testkit::fresh(steps::KIRA).expect("schema")));
        let cx = ctx.clone();
        wait(&ctx, async move {
            for id in ["A", "B", "C"] {
                store.create(&cx, record(id)).await.expect("create");
            }
            let ids = |names: &[&str]| names.iter().map(|&n| n.to_owned()).collect();

            let got = store
                .reorder(&cx, ids(&["C", "A", "B"]))
                .await
                .expect("reorder");
            assert_eq!(order(&got), ["C", "A", "B"]);
            let positions: Vec<_> = got.iter().map(|repo| repo.sort_order).collect();
            assert_eq!(positions, [0, 1, 2]);

            let got = store.reorder(&cx, ids(&["B", "X"])).await.expect("reorder");
            assert_eq!(order(&got), ["B", "C", "A"]);

            store.remove(&cx, "B").await.expect("remove");
            store.create(&cx, record("D")).await.expect("create");
            let got = store.list(&cx).await.expect("list");
            assert_eq!(order(&got), ["C", "A", "D"]);

            let same_checkout = CodeRepo {
                repo_id: "rD".into(),
                ..record("E")
            };
            let again = store.create(&cx, same_checkout).await;
            assert!(matches!(again, Err(StoreError::Exists)));
        })
        .expect("test task");
    }
}

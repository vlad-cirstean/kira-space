//! The rows beside the run files: `scripts`, `script_collections` and the saved secrets.
//! Every call blocks.

use std::collections::HashMap;
use std::sync::Arc;

use kira_base::clock::Clock;
use kira_config::{Projection, ProjectionError};
use kira_service::{ServiceError, codes};
use kira_svc_secrets::{Scope, Secrets, rows as secret_rows};
use kira_svc_store::{Connection, Db};
use kira_wire::Secret;
use kira_wire::scripts::Collection;
use kira_wire::secrets::Status;

use crate::check;
use crate::file::{File, stem_of};
use crate::model::StoreError;
use crate::rows::{ParamSecrets, RowState, Rows, SecretValues};
use crate::sql;

const SCOPE: Scope = Scope::ScriptParam;
const UNREAD: &str = "the storage key has not been read";

type Catalog = kira_svc_agents::provider::Catalog;

fn failed(error: ServiceError) -> StoreError {
    error.message.into()
}

/// The saved values are sealed with the key only once something awaited it.
pub struct ScriptStore {
    db: Db,
    secrets: Arc<Secrets>,
    clock: Arc<dyn Clock>,
    models: Arc<Catalog>,
}

impl ScriptStore {
    pub fn new(db: Db, secrets: Arc<Secrets>, clock: Arc<dyn Clock>, models: Catalog) -> Self {
        Self {
            db,
            secrets,
            clock,
            models: Arc::new(models),
        }
    }

    fn read<T>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T, ServiceError>,
    ) -> Result<T, StoreError> {
        self.db.blocking_read(work).map_err(failed)
    }

    fn write<T>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T, ServiceError>,
    ) -> Result<T, StoreError> {
        self.db.blocking_write(|tx| work(tx)).map_err(failed)
    }
}

/// The given keys first, then the rest in the order they had, numbered from zero.
fn reorder(
    conn: &Connection,
    mut existing: Vec<String>,
    keys: &[String],
    update: &str,
) -> Result<(), ServiceError> {
    let mut ordered = Vec::with_capacity(existing.len());
    for key in keys {
        let Some(at) = existing.iter().position(|have| have == key) else {
            let why = format!("reorder: {key} is not in this set, or is listed twice");
            return Err(ServiceError::new(codes::INTERNAL, why));
        };
        ordered.push(existing.remove(at));
    }
    ordered.append(&mut existing);
    let mut statement = conn.prepare(update)?;
    for (order, key) in ordered.iter().enumerate() {
        statement.execute((key, order as i64))?;
    }
    Ok(())
}

fn strings(
    conn: &Connection,
    statement: &str,
    arg: Option<&str>,
) -> Result<Vec<String>, ServiceError> {
    let mut statement = conn.prepare(statement)?;
    let rows = match arg {
        Some(arg) => statement.query_map([arg], |row| row.get(0))?.collect(),
        None => statement.query_map([], |row| row.get(0))?.collect(),
    };
    let found: Result<_, _> = rows;
    Ok(found?)
}

/// Drops the saved values of `id` but for `keep`.
fn prune_values(conn: &Connection, id: &str, keep: &[String]) -> Result<(), ServiceError> {
    for name in secret_rows::names(conn, SCOPE, id)? {
        if !keep.contains(&name) {
            secret_rows::delete(conn, SCOPE, id, &name)?;
        }
    }
    Ok(())
}

impl Rows for ScriptStore {
    fn states(&self) -> Result<HashMap<String, RowState>, StoreError> {
        self.read(|conn| {
            let mut statement = conn.prepare(sql::STATES)?;
            let states = statement
                .query_map([], |row| {
                    let state = RowState {
                        sort_order: row.get(1)?,
                        created_at: row.get(2)?,
                        updated_at: row.get(3)?,
                        task_id: row.get(4)?,
                        branch_id: row.get(5)?,
                    };
                    Ok((row.get(0)?, state))
                })?
                .collect::<Result<_, _>>()?;
            Ok(states)
        })
    }

    fn collections(&self) -> Result<Vec<Collection>, StoreError> {
        self.read(|conn| {
            let mut statement = conn.prepare(sql::COLLECTIONS)?;
            let collections = statement
                .query_map([], |row| {
                    Ok(Collection {
                        name: row.get(0)?,
                        sort_order: row.get(1)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(collections)
        })
    }

    fn prune_collections(&self) -> Result<(), StoreError> {
        self.write(|tx| {
            tx.execute(sql::COLLECTIONS_PRUNE, [])?;
            Ok(())
        })
    }

    fn rename_collection(&self, name: &str, new_name: &str) -> Result<(), StoreError> {
        self.write(|tx| {
            tx.execute(sql::COLLECTION_RENAME, (name, new_name))?;
            Ok(())
        })
    }

    fn reorder(&self, collection: &str, ids: &[String]) -> Result<(), StoreError> {
        self.write(|tx| {
            let existing = strings(tx, sql::SET_IDS, Some(collection))?;
            reorder(tx, existing, ids, sql::SET_ID_ORDER)
        })
    }

    fn reorder_collections(&self, names: &[String]) -> Result<(), StoreError> {
        self.write(|tx| {
            let existing = strings(tx, sql::SET_NAMES, None)?;
            reorder(tx, existing, names, sql::SET_NAME_ORDER)
        })
    }

    fn set_schedule_target(
        &self,
        id: &str,
        task_id: &str,
        branch_id: &str,
    ) -> Result<bool, StoreError> {
        self.write(|tx| Ok(tx.execute(sql::SET_TARGET, (id, task_id, branch_id))? > 0))
    }
}

impl Projection for ScriptStore {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        self.read(|conn| {
            let mut statement = conn.prepare(sql::LAST_GOOD)?;
            let values = statement
                .query_map([], |row| {
                    let id: String = row.get(0)?;
                    Ok((crate::file::file_name(&id), row.get(1)?))
                })?
                .collect::<Result<_, _>>()?;
            Ok(values)
        })
    }

    fn record(&self, file: &str, value: &str, now: i64) -> Result<(), ProjectionError> {
        let id = stem_of(file).ok_or_else(|| format!("scripts: record {file}: not a run id"))?;
        let mut fields = serde_json::from_str::<File>(value)?.fields();
        check::validate(&mut fields, &self.models)
            .map_err(|error| format!("scripts: record {file}: {error}"))?;
        let params = serde_json::to_string(&fields.params)?;
        let smart = match &fields.smart {
            Some(smart) => serde_json::to_string(smart)?,
            None => String::new(),
        };
        let schedule = match &fields.schedule {
            Some(schedule) => {
                // The target is a state column, not part of the file.
                let mut schedule = schedule.clone();
                schedule.task_id.clear();
                schedule.branch_id.clear();
                serde_json::to_string(&schedule)?
            }
            None => String::new(),
        };
        self.write(|tx| {
            let order: i64 =
                tx.query_row(sql::NEXT_ORDER, [&fields.collection], |row| row.get(0))?;
            let mut statement = tx.prepare(sql::RECORD)?;
            statement.raw_bind_parameter(1, id)?;
            statement.raw_bind_parameter(2, &fields.name)?;
            statement.raw_bind_parameter(3, &fields.command)?;
            statement.raw_bind_parameter(4, &fields.working_dir)?;
            statement.raw_bind_parameter(5, &fields.dir_mode)?;
            statement.raw_bind_parameter(6, &fields.color)?;
            statement.raw_bind_parameter(7, &fields.collection)?;
            statement.raw_bind_parameter(8, order)?;
            statement.raw_bind_parameter(9, now)?;
            statement.raw_bind_parameter(10, &fields.kind)?;
            statement.raw_bind_parameter(11, &params)?;
            statement.raw_bind_parameter(12, &smart)?;
            statement.raw_bind_parameter(13, fields.use_ade_dir)?;
            statement.raw_bind_parameter(14, &schedule)?;
            statement.raw_bind_parameter(15, value)?;
            statement.raw_execute()?;
            if !fields.collection.is_empty() {
                tx.execute(sql::COLLECTION_ADD, [&fields.collection])?;
            }
            Ok(())
        })
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        let Some(id) = stem_of(file) else {
            return Ok(());
        };
        self.write(|tx| {
            tx.execute(sql::FORGET, [id])?;
            prune_values(tx, id, &[])
        })
    }
}

impl ParamSecrets for ScriptStore {
    fn status(&self) -> Status {
        self.secrets.loaded_status()
    }

    fn names(&self) -> Result<HashMap<String, Vec<String>>, StoreError> {
        self.read(|conn| secret_rows::owners(conn, SCOPE))
    }

    fn values(&self, id: &str) -> Result<SecretValues, StoreError> {
        let cipher = self.secrets.loaded().ok_or(UNREAD)?;
        let opened = self.read(|conn| secret_rows::open(conn, cipher, SCOPE, id))?;
        Ok(SecretValues {
            values: opened
                .values
                .into_iter()
                .map(|(name, plain)| (name, Secret(plain.reveal().to_owned())))
                .collect(),
            unreadable: opened.unreadable,
        })
    }

    fn set(&self, id: &str, keep: &[String], put: &[(String, Secret)]) -> Result<(), StoreError> {
        let cipher = match put {
            [] => None,
            _ => Some(self.secrets.loaded().ok_or(UNREAD)?),
        };
        let now = self.clock.now().timestamp().as_millisecond();
        self.write(|tx| {
            prune_values(tx, id, keep)?;
            if let Some(cipher) = cipher {
                for (name, value) in put {
                    secret_rows::put(tx, cipher, SCOPE, id, name, &value.0, now)?;
                }
            }
            Ok(())
        })
    }

    fn prune(&self, id: &str, keep: &[String]) -> Result<(), StoreError> {
        self.write(|tx| prune_values(tx, id, keep))
    }
}

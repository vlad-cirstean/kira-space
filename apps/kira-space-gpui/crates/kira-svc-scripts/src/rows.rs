//! What is kept beside the run files: order, collections, schedule targets and saved secrets.
//! The last good value of a file is `kira_config::Projection`.

use std::collections::{BTreeMap, HashMap};

use kira_wire::Secret;
use kira_wire::scripts::Collection;
use kira_wire::secrets::Status;

use crate::model::StoreError;

/// A script's state columns. Times are milliseconds since the Unix epoch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowState {
    pub sort_order: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub task_id: String,
    pub branch_id: String,
}

pub trait Rows: Send + Sync {
    /// By script id. A script with no row is not listed.
    fn states(&self) -> Result<HashMap<String, RowState>, StoreError>;

    /// In the order the panel shows them.
    fn collections(&self) -> Result<Vec<Collection>, StoreError>;

    /// Drops the order rows of collections no script names.
    fn prune_collections(&self) -> Result<(), StoreError>;

    /// Renames the order row, so the collection keeps its place.
    fn rename_collection(&self, name: &str, new_name: &str) -> Result<(), StoreError>;

    /// A drag order within one set, `""` for the ungrouped scripts.
    fn reorder(&self, collection: &str, ids: &[String]) -> Result<(), StoreError>;

    fn reorder_collections(&self, names: &[String]) -> Result<(), StoreError>;

    /// False for an unknown id.
    fn set_schedule_target(
        &self,
        id: &str,
        task_id: &str,
        branch_id: &str,
    ) -> Result<bool, StoreError>;
}

/// A script's saved secrets opened for a run, by param name.
#[derive(Clone, Debug, Default)]
pub struct SecretValues {
    pub values: BTreeMap<String, Secret>,
    /// Why a saved value did not open; no text holds a value.
    pub unreadable: BTreeMap<String, String>,
}

/// The saved values of secret parameters. A value is sealed by its owner; only a run reads it.
pub trait ParamSecrets: Send + Sync {
    fn status(&self) -> Status;

    /// Script id to the names with a saved value.
    fn names(&self) -> Result<HashMap<String, Vec<String>>, StoreError>;

    /// What a run of script `id` gets. A name with no saved value is in neither map.
    fn values(&self, id: &str) -> Result<SecretValues, StoreError>;

    /// In one step: drops the saved values of `id` but for `keep`, then saves `put`.
    fn set(&self, id: &str, keep: &[String], put: &[(String, Secret)]) -> Result<(), StoreError>;

    /// Drops the saved values of `id` but for `keep`.
    fn prune(&self, id: &str, keep: &[String]) -> Result<(), StoreError>;
}

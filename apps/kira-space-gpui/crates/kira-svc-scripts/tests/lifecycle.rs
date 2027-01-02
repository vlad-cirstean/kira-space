//! A run from create to delete, over a real folder with the kept state held in maps.
#![cfg(test)]

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};

use kira_config::{Projection, ProjectionError};
use kira_svc_agents::provider::Catalog;
use kira_svc_scripts::loader::{Loader, LoaderOptions};
use kira_svc_scripts::model::{Fields, StoreError};
use kira_svc_scripts::rows::{ParamSecrets, RowState, Rows, SecretValues};
use kira_wire::Secret;
use kira_wire::scripts::{Collection, Snapshot};
use kira_wire::secrets::Status;
use serde_json::json;

#[derive(Default)]
struct Kept {
    files: BTreeMap<String, String>,
    rows: HashMap<String, RowState>,
    secrets: HashMap<String, Vec<String>>,
    sealed: Vec<String>,
    next_order: i64,
}

#[derive(Clone, Default)]
struct Store(Arc<Mutex<Kept>>);

impl Store {
    fn kept<T>(&self, f: impl FnOnce(&mut Kept) -> T) -> T {
        f(&mut self.0.lock().expect("lock"))
    }
}

impl Projection for Store {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        Ok(self.kept(|k| k.files.clone().into_iter().collect()))
    }

    fn record(&self, file: &str, value: &str, _now: i64) -> Result<(), ProjectionError> {
        self.kept(|k| {
            k.files.insert(file.to_owned(), value.to_owned());
            let id = file.trim_end_matches(".yaml").to_owned();
            if !k.rows.contains_key(&id) {
                k.next_order += 1;
                let row = RowState {
                    sort_order: k.next_order,
                    ..RowState::default()
                };
                k.rows.insert(id, row);
            }
        });
        Ok(())
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        self.kept(|k| {
            k.files.remove(file);
            k.rows.remove(file.trim_end_matches(".yaml"));
        });
        Ok(())
    }
}

impl Rows for Store {
    fn states(&self) -> Result<HashMap<String, RowState>, StoreError> {
        Ok(self.kept(|k| k.rows.clone()))
    }

    fn collections(&self) -> Result<Vec<Collection>, StoreError> {
        Ok(Vec::new())
    }

    fn prune_collections(&self) -> Result<(), StoreError> {
        Ok(())
    }

    fn rename_collection(&self, _name: &str, _new_name: &str) -> Result<(), StoreError> {
        Ok(())
    }

    fn reorder(&self, _collection: &str, ids: &[String]) -> Result<(), StoreError> {
        self.kept(|k| {
            for (at, id) in ids.iter().enumerate() {
                if let Some(row) = k.rows.get_mut(id) {
                    row.sort_order = at as i64;
                }
            }
        });
        Ok(())
    }

    fn reorder_collections(&self, _names: &[String]) -> Result<(), StoreError> {
        Ok(())
    }

    fn set_schedule_target(
        &self,
        id: &str,
        task_id: &str,
        branch_id: &str,
    ) -> Result<bool, StoreError> {
        Ok(self
            .kept(|k| {
                let row = k.rows.get_mut(id)?;
                task_id.clone_into(&mut row.task_id);
                branch_id.clone_into(&mut row.branch_id);
                Some(())
            })
            .is_some())
    }
}

impl ParamSecrets for Store {
    fn status(&self) -> Status {
        Status {
            available: true,
            ..Status::default()
        }
    }

    fn names(&self) -> Result<HashMap<String, Vec<String>>, StoreError> {
        Ok(self.kept(|k| k.secrets.clone()))
    }

    fn values(&self, _id: &str) -> Result<SecretValues, StoreError> {
        Ok(SecretValues::default())
    }

    fn set(&self, id: &str, keep: &[String], put: &[(String, Secret)]) -> Result<(), StoreError> {
        self.kept(|k| {
            let names = k.secrets.entry(id.to_owned()).or_default();
            names.retain(|n| keep.contains(n));
            for (name, value) in put {
                names.push(name.clone());
                k.sealed.push(value.0.clone());
            }
        });
        Ok(())
    }

    fn prune(&self, id: &str, keep: &[String]) -> Result<(), StoreError> {
        self.kept(|k| {
            if let Some(names) = k.secrets.get_mut(id) {
                names.retain(|n| keep.contains(n));
            }
        });
        Ok(())
    }
}

fn loader(home: &Path, store: &Store, sent: &Arc<Mutex<Vec<Snapshot>>>) -> Arc<Loader> {
    let sent = Arc::clone(sent);
    Loader::new(LoaderOptions {
        dir: home.join("runs"),
        home: home.to_owned(),
        app: "Space".to_owned(),
        space_keys: true,
        models: Catalog {
            aliases: vec!["sonnet".to_owned()],
            default: "sonnet".to_owned(),
            efforts: Vec::new(),
            full_id_prefix: "claude-".to_owned(),
        },
        projection: Arc::new(store.clone()),
        rows: Arc::new(store.clone()),
        secrets: Arc::new(store.clone()),
        now: Box::new(|| 1_800_000_000_000),
        emit: Box::new(move |s| sent.lock().expect("lock").push(s.clone())),
        on_change: Box::new(|| {}),
    })
    .expect("loader")
}

fn fields(value: serde_json::Value) -> Fields {
    let mut base = json!({
        "name": "Deploy", "command": "echo hi", "workingDir": "", "dirMode": "", "color": "",
        "collection": "", "kind": "", "params": [], "smart": null, "useAdeDir": false,
        "schedule": null, "environment": "", "mcp": null
    });
    for (key, value) in value.as_object().expect("object") {
        base[key] = value.clone();
    }
    serde_json::from_value(base).expect("fields")
}

#[test]
fn a_run_lives_in_its_file() {
    let home = tempfile::tempdir().expect("home");
    let store = Store::default();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let loader = loader(home.path(), &store, &sent);
    loader.reload();

    let key = json!({"name": "key", "type": "text", "options": [], "default": [], "required": false, "secret": true});
    let secrets = BTreeMap::from([("key".to_owned(), Some("s3cr3t-value".to_owned()))]);
    let made = loader
        .create(fields(json!({"params": [key]})), &secrets)
        .expect("create");
    assert_eq!(made.id, "deploy");
    assert_eq!(made.saved_secrets, ["key"]);
    let again = loader
        .create(fields(json!({})), &BTreeMap::new())
        .expect("create");
    assert_eq!(again.id, "deploy-2");

    // The value reaches the sealer and nothing else.
    assert_eq!(store.kept(|k| k.sealed.clone()), ["s3cr3t-value"]);
    let file = loader.view("deploy.yaml").expect("view");
    let shown = serde_json::to_string(&*sent.lock().expect("lock")).expect("snapshots");
    for text in [
        &file.text,
        &shown,
        &store.kept(|k| k.files["deploy.yaml"].clone()),
    ] {
        assert!(!text.contains("s3cr3t-value"));
    }

    let count = sent.lock().expect("lock").len();
    loader.reload();
    assert_eq!(
        sent.lock().expect("lock").len(),
        count,
        "an equal snapshot is not sent again"
    );

    // A broken file keeps its last good value and shows its problem.
    let broken = loader
        .save_file("deploy.yaml", "name: [\n", &file.hash)
        .expect("save");
    assert!(broken.problem.is_some() && broken.last_good);
    let snapshot = loader.snapshot().expect("snapshot");
    assert_eq!(snapshot.problems.len(), 1);
    assert_eq!(snapshot.scripts.len(), 2);
    assert!(loader.rename_collection("", "x").is_err());

    // A param that is secret no more loses its value.
    let text = file.text.replace("secret: true", "secret: false");
    loader
        .save_file("deploy.yaml", &text, &broken.hash)
        .expect("save");
    assert!(store.kept(|k| k.secrets["deploy"].is_empty()));

    loader.move_script("deploy-2", "Ops", None).expect("move");
    loader.rename_collection("Ops", "Team").expect("rename");
    let view = loader.view("deploy-2.yaml").expect("view");
    assert!(view.text.contains("collection: Team"));

    let work = home.path().join("automations/deploy-2");
    std::fs::create_dir_all(&work).expect("work folder");
    loader.delete("deploy-2").expect("delete");
    assert!(!work.exists());
    assert!(!home.path().join("runs/deploy-2.yaml").exists());
    assert!(loader.delete("deploy-2").is_err());
    assert!(!loader.has("deploy-2"));
}

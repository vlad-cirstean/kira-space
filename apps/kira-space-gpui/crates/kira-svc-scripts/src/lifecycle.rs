//! What a person does with scripts: create, delete, edit a file, order, group and save secrets.
//! Every change reaches the panel through the loader's snapshot.

use std::collections::{BTreeMap, HashSet};

use kira_base::sync::lock;
use kira_config::{ConfigError, edit_yaml};
use kira_files::{Kind, Service};
use kira_wire::Secret;
use kira_wire::configfs::Edit;
use kira_wire::scripts::{CustomScript, FileView, Param};
use serde_json::Value as Json;

use crate::file::{File, file_name, slug, stem_of};
use crate::loader::Loader;
use crate::model::{Fields, MAX_COLLECTION_RUNES, ScriptError, ScriptsError};
use crate::{check, params, work_dir};

type Result<T> = std::result::Result<T, ScriptsError>;

/// What `set_secrets` does with the saved values of one script.
struct SecretPlan {
    put: Vec<(String, Secret)>,
    cleared: HashSet<String>,
}

fn no_row(what: &str, id: &str) -> String {
    format!("scripts: {what} {id}: no such script")
}

fn required(field: &'static str, value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(ScriptsError::Required(field));
    }
    Ok(())
}

fn collection_name(name: &str) -> Result<&str> {
    let name = name.trim();
    required("collection", name)?;
    if name.chars().count() > MAX_COLLECTION_RUNES {
        return Err(ScriptsError::Contract(format!(
            "collection name is longer than {MAX_COLLECTION_RUNES} characters"
        )));
    }
    Ok(name)
}

fn check_order(ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Err(ScriptsError::Required("ids"));
    }
    let mut seen = HashSet::new();
    if !ids.iter().all(|id| seen.insert(id)) {
        return Err(ScriptsError::Contract("ids must be unique".to_owned()));
    }
    Ok(())
}

impl Loader {
    fn script_by_id(&self, id: &str) -> Result<Option<CustomScript>> {
        Ok(self.snapshot()?.scripts.into_iter().find(|s| s.id == id))
    }

    fn require(&self, what: &str, id: &str) -> Result<CustomScript> {
        self.script_by_id(id)?
            .ok_or_else(|| ScriptsError::NotFound(no_row(what, id)))
    }

    pub fn has(&self, id: &str) -> bool {
        self.script_by_id(id).is_ok_and(|s| s.is_some())
    }

    /// Validates, writes the run file and loads it. Secrets seal after the file lands, and a
    /// schedule's task goes to the state columns.
    pub fn create(
        &self,
        mut fields: Fields,
        secret_values: &BTreeMap<String, Option<String>>,
    ) -> Result<CustomScript> {
        check::validate(&mut fields, self.models())?;
        self.plan_secrets(&fields.params, secret_values)?;
        let target = fields
            .schedule
            .as_ref()
            .map(|s| (s.task_id.clone(), s.branch_id.clone()));
        let text = File::of(&fields)
            .render()
            .map_err(|e| ScriptsError::Store(Box::new(e)))?;
        let id = {
            let _guard = lock(&self.create);
            let id = self.free_id(&slug(&fields.name));
            self.folder.save(&file_name(&id), "", text.as_bytes())?;
            id
        };
        self.reload();
        if self.script_by_id(&id)?.is_none() {
            return Err(ScriptsError::Store(
                format!("scripts: create {id}: the new file was not loaded").into(),
            ));
        }
        if !secret_values.is_empty() {
            self.save_secrets(&id, secret_values)?;
        }
        if let Some((task, branch)) = target.filter(|(task, _)| !task.is_empty()) {
            self.save_target(&id, &task, &branch)?;
        }
        self.broadcast();
        self.require("get", &id)
    }

    /// `base`, or `base-2`, `base-3` and so on: the first id without a file.
    fn free_id(&self, base: &str) -> String {
        let taken = |id: &str| {
            let path = self.dir().join(file_name(id));
            !matches!(Service::host().stat(&path), Err(e) if e.kind() == Kind::NotFound)
        };
        let mut id = base.to_owned();
        let mut n = 2;
        while taken(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// Removes the run file, its row, its saved secrets and its own folder.
    pub fn delete(&self, id: &str) -> Result<()> {
        required("id", id)?;
        let missing = || ScriptsError::BadRequest(no_row("delete", id));
        let file = file_name(id);
        if stem_of(&file).is_none() {
            return Err(missing());
        }
        let path = self.dir().join(&file);
        if self.script_by_id(id)?.is_none() && Service::host().stat(&path).is_err() {
            return Err(missing());
        }
        Service::host().remove(&path).map_err(ScriptsError::Files)?;
        self.reload();
        self.projection.forget(&file).map_err(ScriptsError::Store)?;
        work_dir::remove(&self.home, id);
        self.reload();
        Ok(())
    }

    pub fn view(&self, file: &str) -> Result<FileView> {
        required("file", file)?;
        let view = self
            .folder
            .view(file)
            .ok_or_else(|| ScriptsError::NotFound(format!("scripts: file {file}")))?;
        Ok(FileView {
            file: view.file,
            path: view.path.to_string_lossy().into_owned(),
            text: view.text,
            hash: view.hash,
            problem: view.problem,
            last_good: view.last_good,
            editable: view.editable,
            id: stem_of(file).unwrap_or_default().to_owned(),
        })
    }

    /// Writes the whole text, valid or not; the last good value keeps running. A file changed
    /// since `base_hash` is a conflict.
    pub fn save_file(&self, file: &str, text: &str, base_hash: &str) -> Result<FileView> {
        required("file", file)?;
        if self.folder.get(file).is_none() {
            return Err(ScriptsError::NotFound(format!("scripts: file {file}")));
        }
        self.folder.save(file, base_hash, text.as_bytes())?;
        self.reload();
        self.view(file)
    }

    fn set_collection(&self, id: &str, name: &str) -> Result<()> {
        let file = file_name(id);
        let edit = [Edit {
            path: vec!["collection".to_owned()],
            value: Json::String(name.to_owned()),
            unset: name.is_empty(),
        }];
        let change = |text: &[u8]| {
            let text = String::from_utf8_lossy(text);
            edit_yaml(&text, &edit)
                .map(String::into_bytes)
                .map_err(ConfigError::Edit)
        };
        match self.folder.edit(&file, change, None) {
            Ok(_) => Ok(()),
            Err(ConfigError::Broken { line, .. }) => {
                let message = self
                    .folder
                    .get(&file)
                    .and_then(|e| e.problem)
                    .map(|p| p.message)
                    .unwrap_or_default();
                Err(ScriptsError::BadRequest(format!(
                    "scripts: {file} has a problem (line {line}: {message}); fix it first"
                )))
            }
            Err(ConfigError::EditBreaks(problem)) => Err(ScriptsError::BadRequest(format!(
                "scripts: the edit makes {file} invalid (line {}: {})",
                problem.line, problem.message
            ))),
            Err(error) => Err(error.into()),
        }
    }

    /// The ids of one set in the panel's order, `""` for the ungrouped.
    fn members(&self, collection: &str) -> Result<Vec<String>> {
        Ok(self
            .snapshot()?
            .scripts
            .into_iter()
            .filter(|s| s.collection == collection)
            .map(|s| s.id)
            .collect())
    }

    /// Puts a run into a collection, or out of every one, and places it in that set's order.
    pub fn move_script(&self, id: &str, collection: &str, before: Option<&str>) -> Result<()> {
        required("id", id)?;
        let mut target = collection.trim();
        if !target.is_empty() {
            target = collection_name(target)?;
        }
        let script = self
            .script_by_id(id)?
            .ok_or_else(|| ScriptsError::NotFound(format!("run {id} does not exist")))?;
        if before == Some(id) {
            return Err(ScriptsError::Contract(
                "beforeId must differ from id".to_owned(),
            ));
        }
        if script.collection != target {
            self.set_collection(id, target)?;
            self.reload();
        }
        let mut ids = self.members(target)?;
        ids.retain(|other| other != id);
        let at = match before {
            None => ids.len(),
            Some(before) => ids.iter().position(|o| o == before).ok_or_else(|| {
                ScriptsError::NotFound(format!("run {before} is not in the target set"))
            })?,
        };
        ids.insert(at, id.to_owned());
        self.rows
            .reorder(target, &ids)
            .map_err(ScriptsError::Store)?;
        self.broadcast();
        Ok(())
    }

    /// Renames a collection in every member file, keeping its place. Nothing is written when a
    /// member is broken or the name is taken.
    pub fn rename_collection(&self, name: &str, new_name: &str) -> Result<()> {
        let new_name = collection_name(new_name)?;
        required("name", name)?;
        if new_name == name {
            return Ok(());
        }
        let ids = self.members(name)?;
        if ids.is_empty() {
            return Err(ScriptsError::NotFound(format!(
                "collection {name} does not exist"
            )));
        }
        if !self.members(new_name)?.is_empty() {
            return Err(ScriptsError::BadRequest(format!(
                "collection {new_name} already exists"
            )));
        }
        let broken = |id: &&String| {
            self.folder
                .get(&file_name(id))
                .is_none_or(|e| e.problem.is_some())
        };
        if let Some(id) = ids.iter().find(broken) {
            return Err(ScriptsError::BadRequest(format!(
                "{id} has a problem; fix it before renaming the collection"
            )));
        }
        let renamed = {
            // A reload between two files would prune the renamed order row.
            let _state = lock(&self.state);
            self.rows
                .rename_collection(name, new_name)
                .map_err(ScriptsError::Store)
                .and_then(|()| {
                    ids.iter()
                        .try_for_each(|id| self.set_collection(id, new_name))
                })
        };
        self.reload();
        renamed
    }

    /// Deletes every run of the collection, broken files included.
    pub fn delete_collection(&self, name: &str) -> Result<()> {
        required("name", name)?;
        let ids = self.members(name)?;
        if ids.is_empty() {
            return Err(ScriptsError::NotFound(format!(
                "collection {name} does not exist"
            )));
        }
        ids.iter().try_for_each(|id| self.delete(id))
    }

    fn plan_secrets(
        &self,
        params: &[Param],
        values: &BTreeMap<String, Option<String>>,
    ) -> Result<SecretPlan> {
        use kira_messages::messages::catalog::backend as catalog;
        use kira_messages::text::backend as texts;
        let mut plan = SecretPlan {
            put: Vec::new(),
            cleared: HashSet::new(),
        };
        for (name, value) in values {
            if !params.iter().any(|p| p.secret && &p.name == name) {
                let text = texts::CoreRunsSecretNotParamBody { name }.to_string();
                let key = catalog::CORE_RUNS_SECRET_NOT_PARAM_BODY;
                return Err(ScriptError::filled("", key, text).into());
            }
            match value.as_deref() {
                None => {
                    plan.cleared.insert(name.clone());
                }
                Some("") => {
                    let text = texts::CoreRunsSecretEmptyBody { name }.to_string();
                    let key = catalog::CORE_RUNS_SECRET_EMPTY_BODY;
                    return Err(ScriptError::filled("", key, text).into());
                }
                Some(value) => {
                    params::check_value(value, "")?;
                    plan.put.push((name.clone(), Secret(value.to_owned())));
                }
            }
        }
        if let Some((name, _)) = plan.put.first()
            && !self.secrets.status().available
        {
            return Err(ScriptsError::SecretStoreOff(name.clone()));
        }
        Ok(plan)
    }

    fn save_secrets(&self, id: &str, values: &BTreeMap<String, Option<String>>) -> Result<()> {
        let script = self
            .script_by_id(id)?
            .ok_or_else(|| ScriptsError::BadRequest(no_row("set secrets", id)))?;
        let plan = self.plan_secrets(&script.params, values)?;
        let keep: Vec<String> = script
            .saved_secrets
            .into_iter()
            .filter(|n| !plan.cleared.contains(n) && !plan.put.iter().any(|(put, _)| put == n))
            .collect();
        self.secrets
            .set(id, &keep, &plan.put)
            .map_err(ScriptsError::Store)
    }

    /// Saves (a string) or clears (`None`) the values of a run's secret parameters; an absent name
    /// keeps its value.
    pub fn set_secrets(
        &self,
        id: &str,
        values: &BTreeMap<String, Option<String>>,
    ) -> Result<CustomScript> {
        required("id", id)?;
        self.save_secrets(id, values)?;
        self.broadcast();
        self.require("get", id)
    }

    fn save_target(&self, id: &str, task_id: &str, branch_id: &str) -> Result<()> {
        let branch_id = if task_id.is_empty() { "" } else { branch_id };
        let known = self
            .rows
            .set_schedule_target(id, task_id, branch_id)
            .map_err(ScriptsError::Store)?;
        if !known {
            return Err(ScriptsError::BadRequest(no_row("set schedule target", id)));
        }
        Ok(())
    }

    /// Sets the ADE task and branch a schedule runs in.
    pub fn set_schedule_target(
        &self,
        id: &str,
        task_id: &str,
        branch_id: &str,
    ) -> Result<CustomScript> {
        required("id", id)?;
        self.save_target(id, task_id, branch_id)?;
        self.broadcast();
        self.require("get", id)
    }

    /// A drag order within one set: ungrouped (`""`) or one collection.
    pub fn reorder(&self, collection: &str, ids: &[String]) -> Result<()> {
        check_order(ids)?;
        self.rows
            .reorder(collection, ids)
            .map_err(ScriptsError::Store)?;
        self.broadcast();
        Ok(())
    }

    pub fn reorder_collections(&self, names: &[String]) -> Result<()> {
        check_order(names)?;
        self.rows
            .reorder_collections(names)
            .map_err(ScriptsError::Store)?;
        self.broadcast();
        Ok(())
    }
}

//! Keeps the scripts in step with the run files, and says what the panel shows.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use kira_base::sync::lock;
use kira_base::time::ms_to_iso;
use kira_config::{
    DocModel, Folder, FolderOptions, FolderWatch, Projection, ProjectionError, SchemaError,
};
use kira_svc_agents::provider::Catalog;
use kira_wire::scripts::{CustomScript, FileProblem, Param, Snapshot};
use regex::Regex;

use crate::docs::{self, Decoder};
use crate::file::{FILE_EXT, File, stem_of};
use crate::model::ScriptsError;
use crate::rows::{ParamSecrets, RowState, Rows};
use crate::{check, env_binding, mcp};

pub struct LoaderOptions {
    /// The folder `runs`.
    pub dir: PathBuf,
    /// The app's data folder; a deleted run loses its own folder under it.
    pub home: PathBuf,
    /// `Space` or `Studio`, for the `AGENTS.md` header.
    pub app: String,
    /// Allows `use_ade_dir` in a file.
    pub space_keys: bool,
    /// The models a smart script may name.
    pub models: Catalog,
    pub projection: Arc<dyn Projection>,
    pub rows: Arc<dyn Rows>,
    pub secrets: Arc<dyn ParamSecrets>,
    /// Milliseconds since the Unix epoch.
    pub now: Box<dyn Fn() -> i64 + Send + Sync>,
    /// Broadcasts a changed snapshot. It must not call back into the loader.
    pub emit: Box<dyn Fn(&Snapshot) + Send + Sync>,
    /// Runs after a changed snapshot went out. It must not call back into the loader.
    pub on_change: Box<dyn Fn() + Send + Sync>,
}

/// The last good values, with the saved secrets following the file: a parameter that is secret
/// no more, or a file that is gone, loses its values.
struct Pruning {
    inner: Arc<dyn Projection>,
    secrets: Arc<dyn ParamSecrets>,
}

impl Pruning {
    fn prune(&self, id: &str, params: &[crate::file::FileParam]) -> Result<(), ProjectionError> {
        let saved = self.secrets.names()?;
        let Some(saved) = saved.get(id) else {
            return Ok(());
        };
        let keep: Vec<String> = saved
            .iter()
            .filter(|name| params.iter().any(|p| p.secret && &p.name == *name))
            .cloned()
            .collect();
        if keep.len() != saved.len() {
            self.secrets.prune(id, &keep)?;
        }
        Ok(())
    }
}

impl Projection for Pruning {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        self.inner.snapshot()
    }

    fn record(&self, file: &str, value: &str, now: i64) -> Result<(), ProjectionError> {
        self.inner.record(file, value, now)?;
        match stem_of(file) {
            Some(id) => self.prune(id, &serde_json::from_str::<File>(value)?.params),
            None => Ok(()),
        }
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        self.inner.forget(file)?;
        match stem_of(file) {
            Some(id) => self.prune(id, &[]),
            None => Ok(()),
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    problems: Vec<FileProblem>,
    /// The loaded files by id, each at its last good value.
    files: Vec<(String, File)>,
    /// The last snapshot sent.
    sent: Option<Snapshot>,
}

pub struct Loader {
    pub(crate) folder: Folder<File>,
    pub(crate) decode: Decoder,
    model: DocModel,
    models: Arc<Catalog>,
    pub(crate) home: PathBuf,
    pub(crate) projection: Arc<dyn Projection>,
    pub(crate) rows: Arc<dyn Rows>,
    pub(crate) secrets: Arc<dyn ParamSecrets>,
    emit: Box<dyn Fn(&Snapshot) + Send + Sync>,
    on_change: Box<dyn Fn() + Send + Sync>,
    /// Serializes a reload and what it publishes.
    pub(crate) state: Mutex<State>,
    pub(crate) create: Mutex<()>,
}

impl Loader {
    /// Creates nothing on disk.
    pub fn new(options: LoaderOptions) -> Result<Arc<Self>, SchemaError> {
        let models = Arc::new(options.models);
        let (decode, model) = docs::decoder(&models, options.space_keys, &options.app)?;
        let projection: Arc<dyn Projection> = Arc::new(Pruning {
            inner: options.projection,
            secrets: Arc::clone(&options.secrets),
        });
        let read = Arc::clone(&decode);
        let folder = Folder::new(FolderOptions {
            dir: options.dir,
            ext: FILE_EXT.to_owned(),
            name: Regex::new(r"^[a-z0-9][a-z0-9_-]{0,79}\.yaml$").ok(),
            decode: Box::new(move |file: &str, text: &[u8]| read.decode(file, text)),
            projection: Box::new(Shared(Arc::clone(&projection))),
            now: options.now,
        });
        Ok(Arc::new(Self {
            folder,
            decode,
            model,
            models,
            home: options.home,
            projection,
            rows: options.rows,
            secrets: options.secrets,
            emit: options.emit,
            on_change: options.on_change,
            state: Mutex::default(),
            create: Mutex::default(),
        }))
    }

    pub fn dir(&self) -> &std::path::Path {
        self.folder.dir()
    }

    pub fn models(&self) -> &Catalog {
        &self.models
    }

    /// Loads the folder, writes `AGENTS.md` and watches the folder. A failure of the docs or of
    /// the watch is logged, never fatal. The caller runs the returned task. `reload` gets each
    /// change on the watch's own task, so it moves [`Loader::reload`] to where it may block.
    pub fn start<R: Fn(Arc<Self>) + Send + 'static>(
        self: &Arc<Self>,
        reload: R,
    ) -> Option<(
        FolderWatch,
        impl Future<Output = ()> + Send + 'static + use<R>,
    )> {
        self.reload();
        if let Err(error) = self.folder.write_docs(&self.model) {
            tracing::warn!(scope = "startup", %error, "runs: write AGENTS.md");
        }
        let weak: Weak<Self> = Arc::downgrade(self);
        let changed = move || {
            if let Some(loader) = weak.upgrade() {
                reload(loader);
            }
        };
        match self.folder.watch(changed) {
            Ok(watch) => Some(watch),
            Err(error) => {
                tracing::warn!(scope = "startup", %error, "runs: watch folder");
                None
            }
        }
    }

    pub fn reload(&self) {
        let mut state = lock(&self.state);
        let mut problems = Vec::new();
        let mut files = Vec::new();
        for entry in self.folder.list() {
            let id = stem_of(&entry.file).map(str::to_owned);
            if let Some(problem) = entry.problem {
                problems.push(FileProblem {
                    file: entry.file.clone(),
                    id: id.clone().unwrap_or_default(),
                    line: problem.line,
                    message: problem.message,
                    last_good: entry.value.is_some(),
                });
            }
            if let (Some(id), Some(file)) = (id, entry.value) {
                files.push((id, file));
            }
        }
        if let Err(error) = self.rows.prune_collections() {
            tracing::warn!(scope = "config", %error, "runs: prune collections");
        }
        state.problems = problems;
        state.files = files;
        self.publish(&mut state, false);
    }

    /// Sends the snapshot after a change of state: order, secrets or schedule target.
    pub fn broadcast(&self) {
        let mut state = lock(&self.state);
        self.publish(&mut state, true);
    }

    fn publish(&self, state: &mut State, force: bool) {
        let snapshot = match self.build(state) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                tracing::warn!(scope = "config", %error, "runs: snapshot");
                return;
            }
        };
        if !force && state.sent.as_ref() == Some(&snapshot) {
            return;
        }
        (self.emit)(&snapshot);
        state.sent = Some(snapshot);
        (self.on_change)();
    }

    pub fn snapshot(&self) -> Result<Snapshot, ScriptsError> {
        self.build(&lock(&self.state))
    }

    fn build(&self, state: &State) -> Result<Snapshot, ScriptsError> {
        let rows = self.rows.states().map_err(ScriptsError::Store)?;
        let collections = self.rows.collections().map_err(ScriptsError::Store)?;
        let saved = self.secrets.names().map_err(ScriptsError::Store)?;
        let mut scripts: Vec<CustomScript> = state
            .files
            .iter()
            .filter_map(|(id, file)| {
                let row = rows.get(id)?;
                let saved = saved.get(id).cloned().unwrap_or_default();
                self.script(id, file, row, saved)
            })
            .collect();
        scripts.sort_by(|a, b| (a.sort_order, &a.name).cmp(&(b.sort_order, &b.name)));
        Ok(Snapshot {
            dir: self.dir().to_string_lossy().into_owned(),
            collections,
            scripts,
            problems: state.problems.clone(),
            secret_storage: self.secrets.status(),
        })
    }

    fn script(
        &self,
        id: &str,
        file: &File,
        row: &RowState,
        saved_secrets: Vec<String>,
    ) -> Option<CustomScript> {
        let mut fields = file.fields();
        // Agents' access and the environment are shown as the file says them.
        let access = fields.mcp.clone().map(|mut access| {
            if access.run.is_empty() {
                mcp::RUN_PROMPT.clone_into(&mut access.run);
            }
            if access.mode.is_empty() {
                mcp::MODE_SHORT.clone_into(&mut access.mode);
            }
            access
        });
        let environment = if file.environment.is_empty() {
            env_binding::OFF.to_owned()
        } else {
            file.environment.clone()
        };
        if let Err(error) = check::validate(&mut fields, &self.models) {
            tracing::warn!(
                scope = "config",
                id,
                key = error.key,
                "runs: last good value refused"
            );
            return None;
        }
        if let Some(schedule) = &mut fields.schedule {
            schedule.task_id.clone_from(&row.task_id);
            schedule.branch_id.clone_from(&row.branch_id);
        }
        let params: Vec<Param> = fields.params;
        Some(CustomScript {
            id: id.to_owned(),
            name: fields.name,
            command: fields.command,
            working_dir: fields.working_dir,
            dir_mode: fields.dir_mode,
            color: fields.color,
            collection: fields.collection,
            sort_order: row.sort_order,
            created_at: ms_to_iso(row.created_at),
            updated_at: ms_to_iso(row.updated_at),
            kind: fields.kind,
            params,
            smart: fields.smart,
            use_ade_dir: fields.use_ade_dir,
            schedule: fields.schedule,
            environment,
            mcp: access,
            saved_secrets,
        })
    }
}

/// The folder owns one handle of the projection; the loader keeps the other.
struct Shared(Arc<dyn Projection>);

impl Projection for Shared {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        self.0.snapshot()
    }

    fn record(&self, file: &str, value: &str, now: i64) -> Result<(), ProjectionError> {
        self.0.record(file, value, now)
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        self.0.forget(file)
    }
}

//! The runs a quit or crash ended, offered again until the user answers. Kept in memory, for one
//! app session.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::CORE_SCRIPT_RUN_RESTORE_NOT_OFFERED_BODY;
use kira_messages::text::backend::{
    CoreScriptRunAlreadyRunningBody, CoreScriptRunRestoreNeedsInputBody,
    CoreScriptRunResumeMissingBody,
};
use kira_svc_scripts::model::KIND_SMART;
use kira_wire::preview_text;
use kira_wire::scriptruns::{
    RestoreArgs, RestoreChoice, RestoreItem, RestoreOutcome, RestoreResult, RestoreState, Run,
    StartArgs, Started, Trigger,
};

use crate::error::{ErrorKind, RunError};
use crate::model::RunMode;
use crate::resume::{Resume, add_unique, gone, not_found, resume_args};
use crate::seams::{Replan, RunStore, Scripts};

const READY: &str = "ready";
const RUNNING: &str = "running";
const NEEDS_INPUT: &str = "needsInput";
const GONE: &str = "gone";
const BLOCKED: &str = "blocked";

/// How many characters of its prompt a smart run shows as its command.
const COMMAND_PREVIEW: usize = 160;

/// A script runs once per task and branch.
type Key = (String, String, String);

fn key(run: &Run) -> Key {
    (
        run.script_id.clone(),
        run.task_id.clone(),
        run.branch_id.clone(),
    )
}

pub struct Offer {
    ids: Mutex<Vec<String>>,
    store: Arc<dyn RunStore>,
    scripts: Arc<dyn Scripts>,
    replan: Arc<dyn Replan>,
    resume: Arc<Resume>,
    /// The lock that every start holds.
    starting: Arc<tokio::sync::Mutex<()>>,
}

impl Offer {
    pub fn new(resume: Arc<Resume>, starting: Arc<tokio::sync::Mutex<()>>) -> Self {
        Self {
            ids: Mutex::default(),
            store: Arc::clone(&resume.store),
            scripts: Arc::clone(&resume.scripts),
            replan: Arc::clone(&resume.replan),
            resume,
            starting,
        }
    }

    /// The runs to offer, as the store gave them at the start of the app.
    pub fn set(&self, ids: Vec<String>) {
        *lock(&self.ids) = ids;
    }

    pub fn dismiss(&self) {
        self.set(Vec::new());
    }

    /// Plans every offered run against the script as it is now and says what can start.
    pub async fn state(&self) -> Result<RestoreState, RunError> {
        let mut items = Vec::new();
        for run in self.offered()? {
            items.push(self.item(run).await?);
        }
        Ok(RestoreState { items })
    }

    /// Starts the chosen runs one by one. An id outside the offer refuses the whole call; a run
    /// that fails stays offered.
    pub async fn restore(&self, args: RestoreArgs) -> Result<RestoreResult, RunError> {
        let offered = {
            let ids = lock(&self.ids);
            args.items.iter().all(|choice| ids.contains(&choice.run_id))
        };
        if !offered {
            return Err(RunError::bad_request(
                CORE_SCRIPT_RUN_RESTORE_NOT_OFFERED_BODY.text(),
            ));
        }
        let mut items = Vec::with_capacity(args.items.len());
        for choice in args.items {
            let mut item = RestoreOutcome {
                run_id: choice.run_id.clone(),
                ..RestoreOutcome::default()
            };
            match self.one(&choice).await {
                Ok(started) => item.started = Some(started),
                Err(error) => {
                    error.kind.code().clone_into(&mut item.code);
                    item.error = error.message;
                }
            }
            items.push(item);
        }
        Ok(RestoreResult { items })
    }

    /// The newest offered run of each script, task and branch. A run an agent asked for is left
    /// out: that agent is gone.
    fn offered(&self) -> Result<Vec<Run>, RunError> {
        let ids = lock(&self.ids).clone();
        let mut runs = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(run) = self.store.get(&id)?
                && run.trigger != Trigger::MCP
            {
                runs.push(run);
            }
        }
        runs.sort_by_key(|run| Reverse(ended_at(run)));
        let mut seen = HashSet::new();
        runs.retain(|run| seen.insert(key(run)));
        Ok(runs)
    }

    async fn item(&self, run: Run) -> Result<RestoreItem, RunError> {
        let resume = run.kind == KIND_SMART && run.resumable;
        let mut item = RestoreItem {
            run_id: run.id.clone(),
            script_id: run.script_id.clone(),
            script_name: run.script_name.clone(),
            color: run.color.clone(),
            kind: run.kind.clone(),
            trigger: run.trigger.clone(),
            task_id: run.task_id.clone(),
            task_title: run.task_title.clone(),
            branch_id: run.branch_id.clone(),
            branch_label: run.branch_label.clone(),
            cwd: run.cwd.clone(),
            resume,
            params: run.params.clone(),
            ended_at: ended_at(&run),
            ..RestoreItem::default()
        };
        let Some(script) = self.scripts.get(&run.script_id)? else {
            GONE.clone_into(&mut item.status);
            item.reason = gone().message;
            return Ok(item);
        };
        let (args, mut names) = resume_args(&run, &script);
        // A continued conversation stays with its provider, as a resume does.
        let provider = if resume {
            run.provider.clone()
        } else {
            String::new()
        };
        let mode = RunMode {
            informational: true,
            provider,
            ..RunMode::default()
        };
        let planned = match self.replan.plan(args, mode).await {
            Ok(planned) => planned,
            Err(error) if error.kind == ErrorKind::Internal => return Err(error),
            Err(error) => {
                let status = if error.kind == ErrorKind::NotFound {
                    GONE
                } else {
                    BLOCKED
                };
                status.clone_into(&mut item.status);
                item.reason = error.message;
                return Ok(item);
            }
        };
        let preview = &planned.preview;
        item.script_name.clone_from(&script.name);
        item.color.clone_from(&script.color);
        item.cwd.clone_from(&preview.dir.path);
        item.model.clone_from(&preview.model);
        item.hash.clone_from(&preview.hash);
        item.command = if run.kind == KIND_SMART {
            excerpt(&preview_text(&preview.prompt))
        } else {
            preview.command.clone()
        };
        add_unique(&mut names, &preview.missing);
        let (status, reason) = if !names.is_empty() {
            let names = names.join(", ");
            let text = CoreScriptRunRestoreNeedsInputBody { names: &names };
            (NEEDS_INPUT, text.to_string())
        } else if !preview.blocker.is_empty() {
            (BLOCKED, preview.blocker.clone())
        } else if self
            .store
            .running(&run.script_id, &run.task_id, &run.branch_id)?
            .is_some()
        {
            (RUNNING, already_running(&script.name).message)
        } else {
            (READY, String::new())
        };
        status.clone_into(&mut item.status);
        item.reason = reason;
        Ok(item)
    }

    async fn one(&self, choice: &RestoreChoice) -> Result<Started, RunError> {
        let run = self.store.get(&choice.run_id)?.ok_or_else(not_found)?;
        let started = if run.kind == KIND_SMART && run.resumable {
            self.resume_locked(&run, &choice.hash).await?
        } else {
            let script = self.scripts.get(&run.script_id)?.ok_or_else(gone)?;
            let (args, names) = resume_args(&run, &script);
            if !names.is_empty() {
                let names = names.join(", ");
                let text = CoreScriptRunResumeMissingBody { names: &names };
                return Err(RunError::bad_request(text.to_string()));
            }
            let args = StartArgs {
                script_id: args.script_id,
                params: args.params,
                prompt: args.prompt,
                task_id: args.task_id,
                branch_id: args.branch_id,
                list_tasks: args.list_tasks,
                hash: choice.hash.clone(),
            };
            self.replan.start(args).await?
        };
        self.drop_key(&run)?;
        Ok(started)
    }

    /// Resumes under the start lock, refusing a second live run of the key as a start does.
    async fn resume_locked(&self, run: &Run, hash: &str) -> Result<Started, RunError> {
        let _starting = self.starting.lock().await;
        let live = self
            .store
            .running(&run.script_id, &run.task_id, &run.branch_id)?;
        if live.is_some() {
            return Err(already_running(&run.script_name));
        }
        self.resume.resume_shown(&run.id, Some(hash)).await
    }

    /// Takes a started run, and every other offered run of its key, out of the offer.
    fn drop_key(&self, started: &Run) -> Result<(), RunError> {
        let wanted = key(started);
        let ids = lock(&self.ids).clone();
        let mut taken = HashSet::from([started.id.clone()]);
        for id in ids {
            if let Some(other) = self.store.get(&id)?
                && key(&other) == wanted
            {
                taken.insert(id);
            }
        }
        lock(&self.ids).retain(|id| !taken.contains(id));
        Ok(())
    }
}

pub(crate) fn already_running(name: &str) -> RunError {
    let text = CoreScriptRunAlreadyRunningBody { name: &name };
    RunError::new(ErrorKind::Conflict, text.to_string())
}

fn ended_at(run: &Run) -> i64 {
    run.finished_at.unwrap_or(run.created_at)
}

/// One line of `text`, cut at [`COMMAND_PREVIEW`] characters.
fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(COMMAND_PREVIEW) {
        Some((cut, _)) => format!("{}\u{2026}", &line[..cut]),
        None => line,
    }
}

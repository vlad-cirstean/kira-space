//! Edit drafts per container for the window, and what every apply is doing and last reported.

use std::collections::{HashMap, HashSet};

use gpui::{App, Context};
use kira_core::behaviour::action::is_conflict;
use kira_core::view::toasts::toast_error;
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_wire::bridge as b;
use kira_wire::docker::{EditSpec, IdArgs, InPlaceSpec, RecreateArgs, RecreateSpec, UpdateArgs};

use super::edit_diff::{Change, Section, changes, in_place_for_apply, merge3};
use super::store::{DetailTab, Docker};

pub(super) struct Draft {
    pub(super) base: EditSpec,
    pub(super) in_place: InPlaceSpec,
    pub(super) recreate: RecreateSpec,
    /// The labels as the form lists them: a map would reorder a row while its key is typed.
    pub(super) labels: Vec<(String, String)>,
    /// The container changed under a dirty draft: reload, or keep editing old data.
    pub(super) stale: bool,
}

impl Draft {
    fn fresh(spec: EditSpec) -> Self {
        let mut draft = Self {
            in_place: spec.in_place.clone(),
            recreate: spec.recreate.clone(),
            labels: Vec::new(),
            base: spec,
            stale: false,
        };
        draft.list_labels();
        draft
    }

    fn list_labels(&mut self) {
        self.labels = self
            .recreate
            .labels
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
    }

    pub(super) fn collect_labels(&mut self) {
        self.recreate.labels = self.labels.iter().cloned().collect();
    }

    pub(super) fn changes(&self, cx: &App) -> Vec<Change> {
        changes(
            (&self.base.in_place, &self.base.recreate),
            (&self.in_place, &self.recreate),
            cx,
        )
    }

    fn is_clean(&self) -> bool {
        self.in_place == self.base.in_place && self.recreate == self.base.recreate
    }

    /// Re-bases onto a newer spec, keeping every field the user edited.
    fn rebase(&mut self, spec: EditSpec) {
        self.in_place = merge3(&self.base.in_place, &self.in_place, &spec.in_place);
        self.recreate = merge3(&self.base.recreate, &self.recreate, &spec.recreate);
        self.base = spec;
        self.stale = false;
        self.list_labels();
    }

    pub(super) fn has_now_changes(&self) -> bool {
        in_place_for_apply(&self.base.in_place, &self.in_place) != self.base.in_place
    }
}

pub(super) struct Failure {
    pub(super) message: String,
    pub(super) code: String,
    pub(super) restored: bool,
}

impl Failure {
    fn of(error: &CallError) -> Self {
        let (code, restored) = match error {
            CallError::Remote(wire) => (
                wire.code.clone(),
                wire.details
                    .as_ref()
                    .and_then(|d| d.get("restored"))
                    .and_then(serde_json::Value::as_bool)
                    == Some(true),
            ),
            _ => ("E_INTERNAL".to_owned(), false),
        };
        Self {
            message: error_text(error),
            code,
            restored,
        }
    }
}

#[derive(Default)]
pub(super) struct Edits {
    pub(super) drafts: HashMap<String, Draft>,
    pub(super) applying: HashMap<String, Section>,
    pub(super) warnings: HashMap<String, Vec<String>>,
    pub(super) failure: HashMap<String, Failure>,
    /// The next spec of these containers carries the user's own change.
    rebase_once: HashSet<String>,
    /// The container whose recreate waits for a confirmation.
    pub(super) confirming: Option<String>,
}

impl Edits {
    /// Takes a fetched spec: creates the draft, follows a clean one, flags a dirty one stale.
    pub(super) fn ensure(&mut self, spec: EditSpec) -> bool {
        let id = spec.id.clone();
        let Some(draft) = self.drafts.get_mut(&id) else {
            self.drafts.insert(id, Draft::fresh(spec));
            return true;
        };
        if draft.base.base_hash == spec.base_hash {
            return false;
        }
        if draft.is_clean() {
            *draft = Draft::fresh(spec);
        } else if self.applying.get(&id) == Some(&Section::InPlace) || self.rebase_once.remove(&id)
        {
            draft.rebase(spec);
        } else if draft.stale {
            return false;
        } else {
            draft.stale = true;
        }
        true
    }

    pub(super) fn reset(&mut self, id: &str, section: Section) {
        if let Some(draft) = self.drafts.get_mut(id) {
            match section {
                Section::InPlace => draft.in_place = draft.base.in_place.clone(),
                Section::Recreate => {
                    draft.recreate = draft.base.recreate.clone();
                    draft.list_labels();
                }
            }
        }
    }

    fn discard(&mut self, id: &str) {
        self.drafts.remove(id);
        self.applying.remove(id);
        self.warnings.remove(id);
        self.failure.remove(id);
        self.rebase_once.remove(id);
    }

    fn begin(&mut self, id: &str, section: Section) {
        self.applying.insert(id.to_owned(), section);
        self.warnings.remove(id);
        self.failure.remove(id);
    }

    fn fail(&mut self, id: &str, error: &CallError) -> bool {
        let failure = Failure::of(error);
        let conflict = is_conflict(error);
        if conflict && let Some(draft) = self.drafts.get_mut(id) {
            draft.stale = true;
        }
        self.failure.insert(id.to_owned(), failure);
        conflict
    }
}

impl Docker {
    pub(super) fn apply_in_place(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.edits.drafts.get(id) else {
            return;
        };
        let args = (UpdateArgs {
            id: id.to_owned(),
            base_hash: draft.base.base_hash.clone(),
            spec: in_place_for_apply(&draft.base.in_place, &draft.in_place),
        },);
        self.edits.begin(id, Section::InPlace);
        let call = client::call(b::DOCKER_SERVICE_UPDATE_CONTAINER, args, cx);
        Self::settle(
            id.to_owned(),
            call,
            cx,
            |this, id, result, _| match result {
                Ok(done) => {
                    this.edits.warnings.insert(id.clone(), done.warnings);
                    this.edits.rebase_once.insert(id);
                }
                Err(error) => {
                    if !this.edits.fail(&id, &error) {
                        this.edits.rebase_once.insert(id);
                    }
                }
            },
        );
    }

    pub(super) fn confirm_recreate(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.edits.confirming = id;
        cx.notify();
    }

    pub(super) fn recreate_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.edits.confirming.take() else {
            return;
        };
        let Some(draft) = self.edits.drafts.get(&id) else {
            return;
        };
        let args = (RecreateArgs {
            id: id.clone(),
            base_hash: draft.base.base_hash.clone(),
            in_place: draft.in_place.clone(),
            recreate: draft.recreate.clone(),
        },);
        self.edits.begin(&id, Section::Recreate);
        let call = client::call(b::DOCKER_SERVICE_RECREATE_CONTAINER, args, cx);
        Self::settle(id, call, cx, |this, id, result, cx| match result {
            Ok(done) => {
                this.exec_close_all(&id, cx);
                this.edits.discard(&id);
                this.edits.warnings.insert(done.id.clone(), done.warnings);
                this.open_container(&done.id, DetailTab::Edit, cx);
            }
            Err(error) => {
                this.edits.fail(&id, &error);
            }
        });
    }

    /// Waits for an apply of `id`'s draft, hands `done` the answer and re-reads the engine.
    fn settle<R: serde::de::DeserializeOwned + 'static>(
        id: String,
        call: client::Call<R>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, String, Result<R, CallError>, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                this.edits.applying.remove(&id);
                done(this, id, result, cx);
                Self::reread(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Drops the draft of `id` and starts over from what the engine says now.
    pub(super) fn reload_edit(&mut self, id: &str, cx: &mut Context<Self>) {
        let args = (IdArgs { id: id.to_owned() },);
        let call = client::call(b::DOCKER_SERVICE_CONTAINER_EDIT_SPEC, args, cx);
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let spec = call.wait().await;
            this.update(cx, |this, cx| {
                let spec = match spec {
                    Ok(spec) => spec,
                    Err(error) => {
                        if let Some(window) = cx.active_window() {
                            toast_error(window.window_id(), error_text(&error), cx);
                        }
                        return;
                    }
                };
                this.keep_edit_spec(&id, spec.clone(), cx);
                this.edits.discard(&id);
                this.edits.ensure(spec);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

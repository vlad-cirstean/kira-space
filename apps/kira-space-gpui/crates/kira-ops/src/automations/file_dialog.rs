//! One run file as a form and its YAML over one draft, saved against the hash it was read at.
//! A form edit becomes node edits the server applies to the text, so comments and key order stay.

use super::strip::smart_badge;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_ui::controls::{BadgeVariant, badge, hint};
use kira_ui::layout::row;
use kira_ui::scale::Space;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Subscription,
    WeakEntity, Window,
};
use gpui_component::input::TextareaMode;
use kira_core::behaviour::action::held;
use kira_core::behaviour::config_draft::{self, ConfigForm, ConfigFormHost};
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::text::t;
use kira_core::view::config_secrets::ConfigSecrets;
use kira_core::view::dialog_host::{DialogView, SaveFooter, framed, guarded, submits};
use kira_core::view::toasts::toast_lost;
use kira_core::work::git_credential::Secret;
use kira_editor::Editor;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::{self, Call, CallError};
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_query::query::Query;
use kira_studio::environments::config_form::{covers, diff};
use kira_ui::forms::SuggestField;
use kira_ui::mark::mark;
use kira_ui::overlay::DialogSize;
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::timer::Debounce;
use kira_wire::Json;
use kira_wire::bridge as b;
use kira_wire::configfs::{Edit, FormResult, Problem};
use kira_wire::model::Environment;
use kira_wire::scripts::{FileArgs, FileView, FormArgs, SaveFileArgs, SetSecretsArgs};

use super::config_name;
use super::data::Automations;
use super::dialogs::Dialogs;
use super::file_schedule::Fires;
use super::file_smart::Servers;
use super::flow::Win;
use super::form_parts::Boxes;
use super::host::{Slot, close};
use super::run_model::{self, LEAVES, is_smart, pointers, put};
use super::vars::ScriptVars;
use crate::config_pane::{self, ConfigPane};

const APPLY_DELAY: Duration = Duration::from_millis(250);

/// Puts an answer in the file read's cache, so that the draft never follows an older text.
fn publish_file(view: &FileView, cx: &App) {
    let args = FileArgs {
        file: view.file.clone(),
    };
    client::set_answer(b::CUSTOM_SCRIPTS_SERVICE_FILE, (args,), view.clone(), cx);
}

/// Typed values by param name; `None` clears the saved one.
type TypedSecrets = BTreeMap<String, Option<Secret>>;

/// Sends the typed secrets to the store; runs to its end whoever still waits. A failure after
/// `dialog` closed is a toast.
fn send_secrets(
    id: String,
    values: &TypedSecrets,
    dialog: WeakEntity<FileDialog>,
    name: String,
    cx: &App,
) -> impl Future<Output = Result<(), CallError>> + use<> {
    let values = values
        .iter()
        .map(|(name, value)| {
            let value = value.as_ref().map(|secret| secret.expose().to_owned());
            (name.clone(), value)
        })
        .collect();
    let args = SetSecretsArgs { id, values };
    let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_SET_SECRETS, (args,), cx);
    let work = async move {
        call.wait().await?;
        Ok(())
    };
    held(cx, work, move |result, cx| {
        if let Err(error) = result
            && dialog.upgrade().is_none()
        {
            toast_lost(format!("{name}: {}", error_text(error)), cx);
        }
    })
}

pub(crate) struct FileDialog {
    file: String,
    dialogs: Entity<Dialogs>,
    pub(super) store: Entity<Automations>,
    stored: Option<Query<FileView>>,
    draft: GuardedDraft<String>,
    editor: Entity<Editor>,
    error: Option<String>,
    top: bool,
    section: &'static str,
    /// What the form shows, and what it last agreed with the text on.
    pub(super) form: ConfigForm,
    apply: Debounce<Self>,
    reread: Debounce<Self>,
    pub(super) boxes: Boxes<Self>,
    /// What the body field reads, refreshed each draw.
    pub(super) vars: Rc<RefCell<ScriptVars>>,
    pub(super) body: Option<Entity<SuggestField<TextareaMode>>>,
    /// Typed values of secret params; `None` clears the saved one. Never part of the file.
    pub(super) secrets: BTreeMap<String, Option<String>>,
    pub(super) shown_secrets: Vec<String>,
    pub(super) saved_section: Option<Entity<ConfigSecrets>>,
    pub(super) environments: Vec<Environment>,
    pub(super) folder: Option<kira_wire::scripts::Dir>,
    pub(super) servers: Servers,
    pub(super) fires: Fires,
    _subscriptions: Vec<Subscription>,
}

impl DialogView for FileDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Slot for FileDialog {
    type Key = String;

    fn wanted(dialogs: &Dialogs) -> Option<String> {
        dialogs.file.clone()
    }

    fn clear(dialogs: &mut Dialogs) {
        dialogs.file = None;
    }

    fn build(file: String, win: &Win, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dialogs = Dialogs::of(&win.key, cx);
        Self::new(file, dialogs, window, cx)
    }
}

impl FileDialog {
    fn new(
        file: String,
        dialogs: Entity<Dialogs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = Automations::of(cx);
        let args = FileArgs { file: file.clone() };
        let (editor, stored) = config_pane::sources(
            msg::FILE_FIELD_ARIA,
            b::CUSTOM_SCRIPTS_SERVICE_FILE,
            args,
            window,
            cx,
        );
        let mut subscriptions = vec![cx.observe(&store, |this, _, cx| {
            // A file written elsewhere is read again while there is nothing to lose.
            if !this.draft.dirty() {
                client::invalidate(&Prefix::method(b::CUSTOM_SCRIPTS_SERVICE_FILE), cx);
            }
            cx.notify();
        })];
        let follow = config_pane::follow(stored.as_ref(), &editor, Self::load, window, cx);
        subscriptions.extend(follow);
        Self {
            file,
            dialogs,
            store,
            stored,
            draft: GuardedDraft::new(String::new()),
            editor,
            error: None,
            top: true,
            section: "script",
            form: ConfigForm::default(),
            apply: Debounce::new(APPLY_DELAY),
            reread: Debounce::new(APPLY_DELAY),
            boxes: Boxes::default(),
            vars: Rc::default(),
            body: None,
            secrets: BTreeMap::new(),
            shown_secrets: Vec::new(),
            saved_section: None,
            environments: Vec::new(),
            folder: None,
            servers: Servers::default(),
            fires: Fires::default(),
            _subscriptions: subscriptions,
        }
    }

    config_pane::stored_view!(pub(super) FileView);

    /// Takes a read file in while the draft is untouched.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(source) = self.source(cx) else {
            return;
        };
        self.draft.follow(Some(&source));
        config_pane::show_draft(self, window, cx);
        if !self.draft.dirty() && self.form.decoded() != Some(self.draft.draft().as_str()) {
            config_draft::decode(self, cx);
        }
    }

    /// Writes one key of the model; the text follows once the typing pauses.
    pub(super) fn set(&mut self, path: &[&str], value: Option<Json>, cx: &mut Context<Self>) {
        put(&mut self.form.model, path, value);
        self.apply.call(cx, config_draft::apply::<Self>);
        cx.notify();
    }

    /// The typed secrets whose param is still a secret text.
    fn live_secrets(&self) -> TypedSecrets {
        let live: Vec<String> = run_model::list_at(&self.form.model, &["params"])
            .iter()
            .filter(|p| {
                run_model::flag_at(p, &["secret"]) && run_model::text_at(p, &["type"]) == "text"
            })
            .map(|p| run_model::text_at(p, &["name"]))
            .collect();
        self.secrets
            .iter()
            .filter(|(name, _)| live.contains(name))
            .map(|(name, value)| (name.clone(), value.clone().map(Secret::from)))
            .collect()
    }

    fn can_save(&self) -> bool {
        let text = self.draft.dirty() && !(self.section != "yaml" && self.form.problem.is_some());
        !self.draft.saving() && (text || !self.live_secrets().is_empty())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save() {
            return;
        }
        config_pane::save(self, self.section == "yaml", Self::commit, cx);
    }

    /// The file first, then the typed secrets; secrets alone leave the file as it is.
    fn commit(&mut self, cx: &mut Context<Self>) {
        if self.draft.dirty() {
            self.write(cx);
        } else {
            self.flush_secrets(cx);
        }
    }

    fn write(&mut self, cx: &mut Context<Self>) {
        let file = self.file.clone();
        // Taken now: the store gets them even when the dialog is gone by the time the file lands.
        let secrets = self.live_secrets();
        let this = cx.weak_entity();
        let name = config_name(&self.file).to_owned();
        config_draft::write(
            self,
            b::CUSTOM_SCRIPTS_SERVICE_SAVE_FILE,
            move |text, base_hash| SaveFileArgs {
                file,
                text,
                base_hash,
            },
            move |saved: FileView, cx| {
                publish_file(&saved, cx);
                if !secrets.is_empty() && !saved.id.is_empty() {
                    let sent = send_secrets(saved.id, &secrets, this.clone(), name, cx);
                    this.update(cx, |_, cx| Self::follow_flush(secrets, sent, cx))
                        .ok();
                }
                saved.hash
            },
            |_, _| {},
            cx,
        );
    }

    fn flush_secrets(&mut self, cx: &mut Context<Self>) {
        let values = self.live_secrets();
        let Some(id) = self.view(cx).map(|v| v.id.clone()) else {
            return;
        };
        if values.is_empty() || id.is_empty() {
            return;
        }
        let name = config_name(&self.file).to_owned();
        let sent = send_secrets(id, &values, cx.weak_entity(), name, cx);
        Self::follow_flush(values, sent, cx);
    }

    fn follow_flush(
        values: TypedSecrets,
        sent: impl Future<Output = Result<(), CallError>> + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let result = sent.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        // One typed while the call ran is still to be saved.
                        this.secrets.retain(|name, value| {
                            values.get(name).is_none_or(|sent| {
                                sent.as_ref().map(Secret::expose) != value.as_deref()
                            })
                        });
                        this.error = None;
                    }
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn read_again(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let args = FileArgs {
            file: self.file.clone(),
        };
        let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_FILE, (args,), cx);
        config_pane::reread(
            call,
            window,
            cx,
            move |this: &mut Self, fresh, window, cx| {
                publish_file(&fresh, cx);
                let source = Source::text(&fresh.text, &fresh.hash);
                config_pane::adopt(this, &source, keep, Self::write, window, cx);
            },
        );
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.source(cx);
        self.secrets.clear();
        config_pane::discard(self, source, window, cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        close::<Self>(&self.dialogs, cx);
    }

    fn show_section(&mut self, section: &'static str, cx: &mut Context<Self>) {
        self.section = section;
        if section != "yaml" && self.form.decoded() != Some(self.draft.draft().as_str()) {
            self.reread.cancel();
            config_draft::decode(self, cx);
        }
        cx.notify();
    }

    fn sections(&self) -> Vec<&'static str> {
        let smart = is_smart(&self.form.model);
        let mut out = vec!["script"];
        if smart {
            out.push("smart");
        }
        out.extend(["folder", "schedule", "params"]);
        if !smart {
            out.push("mcp");
        }
        out.push("yaml");
        out
    }

    fn error_count(&self, section: &str, cx: &App) -> usize {
        if section == "yaml" {
            return 0;
        }
        let server = self.form.problem.as_ref().is_some_and(|p| {
            !p.path.is_empty() && pointers(section).iter().any(|c| covers(&p.path, c))
        });
        let client = match section {
            "smart" => usize::from(run_model::budget_error(&self.form.model, cx).is_some()),
            "params" => run_model::param_errors(&self.form.model, cx)
                .iter()
                .map(Vec::len)
                .sum(),
            "schedule" => {
                usize::from(run_model::cron_error(&self.form.model, cx).is_some())
                    + usize::from(self.fires.error.is_some())
            }
            _ => 0,
        };
        usize::from(server) + client
    }

    pub(super) fn error_for(&self, pointer: &str) -> Option<String> {
        config_pane::error_for(&self.form, pointer)
    }

    fn unclaimed(&self) -> Option<&Problem> {
        let claimed = self.sections().into_iter().flat_map(pointers);
        config_pane::unclaimed(&self.form, claimed.copied())
    }

    fn tab_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let sections = self.sections();
        let specs = sections
            .iter()
            .map(|&id| {
                let label = match id {
                    "script" => common::SCRIPT_LABEL,
                    "smart" => common::SMART_LABEL,
                    "folder" => msg::FORM_FOLDER_LABEL,
                    "schedule" => msg::SCHEDULE_TITLE_LABEL,
                    "params" => common::FIELD_PARAMETERS_LABEL,
                    "mcp" => common::MCP_LABEL,
                    _ => common::YAML_LABEL,
                };
                TabSpec::new(id, t(cx, label, &[])).testid(format!("run-file-tab-{id}"))
            })
            .collect();
        let weak = cx.weak_entity();
        let bar = tabs("run-file-tabs", specs, self.section).on_select(move |id, _, cx| {
            let id = id.to_owned();
            weak.update(cx, |this, cx| {
                if let Some(section) = this.sections().into_iter().find(|s| *s == id) {
                    this.show_section(section, cx);
                }
            })
            .ok();
        });
        let mut badges = row(Space::S2);
        for &id in &sections {
            let count = self.error_count(id, cx);
            if count > 0 {
                badges = badges.child(
                    badge(format!("run-file-tab-{id}-errors"))
                        .variant(BadgeVariant::Error)
                        .label(count.to_string()),
                );
            }
        }
        row(Space::S2).child(bar).child(badges).into_any_element()
    }

    fn form_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        out.extend(config_pane::unreadable(self, true, cx));
        if let Some(problem) = self.unclaimed().cloned() {
            out.push(config_pane::form_problem(
                "run-file-problem",
                "run-file-problem-show-yaml",
                &problem,
                cx,
            ));
        }
        if self.form.model.is_object() {
            out.push(match self.section {
                "smart" => self.smart_tab(window, cx),
                "folder" => self.folder_tab(cx),
                "schedule" => self.schedule_tab(window, cx),
                "params" => self.params_tab(window, cx),
                "mcp" => self.mcp_tab(window, cx),
                _ => self.script_tab(window, cx),
            });
        }
        out
    }

    /// What stands in for the form until the file is read.
    fn unread(&self, cx: &App) -> AnyElement {
        let error = self.stored.as_ref().and_then(|q| q.state(cx).error);
        let state = error.map_or(QueryState::Loading, |error| {
            query_failed(error, |_, cx| {
                client::invalidate(&Prefix::method(b::CUSTOM_SCRIPTS_SERVICE_FILE), cx);
            })
        });
        query_state(QueryVariant::Inline, state, cx)
            .error_testid("run-file-error")
            .element()
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.view(cx) else {
            return vec![self.unread(cx)];
        };
        let (last_good, editable) = (view.last_good, view.editable);
        let mut out = Vec::new();
        if last_good {
            out.push(
                mark(
                    "run-file-last-good",
                    hint(t(cx, msg::FILE_LAST_GOOD_HINT, &[])),
                )
                .into_any_element(),
            );
        }
        if !editable {
            out.extend(config_pane::unreadable(self, false, cx));
            out.push(
                mark(
                    "run-file-read-only",
                    hint(t(cx, common::CONTENT_READ_ONLY_HINT, &[])),
                )
                .into_any_element(),
            );
        } else {
            if self.section == "yaml" {
                out.extend(config_pane::unreadable(self, false, cx));
                out.push(config_pane::text_editor("run-file-text", self, cx));
                out.extend(self.secrets_section(window, cx));
            } else {
                out.extend(self.form_body(window, cx));
            }
        }
        let error = self.draft.save_error().map(str::to_owned);
        out.extend(config_pane::save_failure(
            "run-file",
            error.or_else(|| self.error.clone()),
            self.draft.conflict(),
            cx,
        ));
        out
    }
}

impl ConfigPane for FileDialog {
    config_pane::pane_parts!();

    fn show_yaml(&mut self, cx: &mut Context<Self>) {
        self.show_section("yaml", cx);
    }
}

impl ConfigFormHost for FileDialog {
    kira_core::form_parts!();

    fn form_call(&self, text: String, edits: Vec<Edit>, cx: &App) -> Call<FormResult> {
        let args = FormArgs {
            file: self.file.clone(),
            text,
            edits,
        };
        client::call(b::CUSTOM_SCRIPTS_SERVICE_FORM, (args,), cx)
    }

    fn form_edits(baseline: &Json, model: &Json) -> Vec<Edit> {
        diff(LEAVES, baseline, model)
    }

    fn form_applied(&mut self, cx: &mut Context<Self>) {
        if self.form.problem.is_none() {
            self.commit(cx);
        }
    }
}

impl Render for FileDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let script = self
            .view(cx)
            .and_then(|v| self.store.read(cx).script(&v.id, cx))
            .map(|s| s.name.clone());
        let title = script.unwrap_or_else(|| config_name(&self.file).to_owned());
        let body = self.body(window, cx);
        let surface = framed("run-file-dialog", title, cx)
            .close_testid("run-file-close")
            .size(DialogSize::Xxl)
            .fixed_height(true)
            .dirty(self.draft.dirty())
            .top(self.top)
            .keep_on_outside_click();
        let mut surface = guarded(surface, |this: &mut Self, _, cx| this.close(cx), cx);
        if is_smart(&self.form.model) {
            surface = surface.body(smart_badge());
        }
        if self.view(cx).is_some_and(|v| v.editable) {
            surface = surface.tab_strip(self.tab_bar(cx));
        }
        for child in body {
            surface = surface.body(child);
        }
        let footer = SaveFooter {
            discard_testid: "run-file-discard",
            save_testid: "run-file-save",
            dirty: self.draft.dirty(),
            can_save: self.can_save(),
            saving: self.draft.saving(),
        };
        let surface = footer.on(surface, Self::discard, Self::save, cx);
        submits(surface, |this: &mut Self, _, cx| this.save(cx), cx)
    }
}

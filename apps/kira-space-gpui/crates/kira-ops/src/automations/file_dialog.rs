//! One run file as a form and its YAML over one draft, saved against the hash it was read at.
//! A form edit becomes node edits the server applies to the text, so comments and key order stay.

use std::collections::BTreeMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::behaviour::draft::{ApplyQueue, GuardedDraft, Source};
use kira_core::text::t;
use kira_core::view::config_secrets::ConfigSecrets;
use kira_core::view::confirm::ask_discard;
use kira_core::view::dialog_host::DialogView;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::environments::config_form::{covers, diff};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, save_error,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::timer::Debounce;
use kira_ui::tokens::{colours, lengths};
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
use super::form_parts::{Boxes, row};
use super::host::{Slot, close};
use super::run_model::{self, LEAVES, is_smart, pointers, put};

const APPLY_DELAY: Duration = Duration::from_millis(250);

/// Puts an answer in the file read's cache, so that the draft never follows an older text.
fn publish_file(view: &FileView, cx: &App) {
    let args = FileArgs {
        file: view.file.clone(),
    };
    if let Ok(key) = Key::new(b::CUSTOM_SCRIPTS_SERVICE_FILE, &(args,)) {
        client::set(&key, view.clone(), cx);
    }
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
    pub(super) model: Json,
    baseline: Json,
    /// The draft text `model` was read from.
    decoded: Option<String>,
    problem: Option<Problem>,
    queue: ApplyQueue,
    apply: Debounce<Self>,
    reread: Debounce<Self>,
    pub(super) boxes: Boxes,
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
        let options = EditorOptions {
            language: EditorLanguage::Yaml,
            label: t(cx, msg::FILE_FIELD_ARIA, &[]).into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, "", window, cx);
        let store = Automations::of(cx);
        let args = FileArgs { file: file.clone() };
        let stored = Key::new(b::CUSTOM_SCRIPTS_SERVICE_FILE, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions = vec![cx.observe(&store, |this, _, cx| {
            // A file written elsewhere is read again while there is nothing to lose.
            if !this.draft.dirty() {
                client::invalidate(&Prefix::method(b::CUSTOM_SCRIPTS_SERVICE_FILE), cx);
            }
            cx.notify();
        })];
        subscriptions.extend(stored.as_ref().map(|q| q.observe(cx)));
        subscriptions.push(cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.load(window, cx);
        }));
        subscriptions.push(cx.subscribe(&editor, |this, editor, event, cx| {
            if *event == EditorEvent::Changed {
                let text = editor.read(cx).text(cx).to_string();
                if text != *this.draft.draft() {
                    this.draft.edit(text);
                    this.reread.call(cx, Self::decode);
                    cx.notify();
                }
            }
        }));
        // A cached answer sends no notify, so it is read here.
        cx.defer_in(window, |this, window, cx| this.load(window, cx));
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
            model: Json::Null,
            baseline: Json::Null,
            decoded: None,
            problem: None,
            queue: ApplyQueue::default(),
            apply: Debounce::new(APPLY_DELAY),
            reread: Debounce::new(APPLY_DELAY),
            boxes: Boxes::default(),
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

    pub(super) fn view<'a>(&'a self, cx: &'a App) -> Option<&'a FileView> {
        self.stored.as_ref().and_then(|q| q.state(cx).data)
    }

    /// Takes a read file in while the draft is untouched.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view(cx) else {
            return;
        };
        let source = Source {
            value: view.text.clone(),
            hash: view.hash.clone(),
        };
        self.draft.follow(Some(&source));
        self.show_draft(window, cx);
        if !self.draft.dirty() && self.decoded.as_deref() != Some(self.draft.draft().as_str()) {
            self.decode(cx);
        }
    }

    fn show_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.draft.draft().clone();
        if self.editor.read(cx).text(cx).as_ref() != text {
            self.editor
                .update(cx, |editor, cx| editor.set_text(text, window, cx));
        }
    }

    fn ask_form(
        &self,
        text: String,
        edits: Vec<Edit>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<FormResult, String>, &mut Context<Self>) + 'static,
    ) {
        let args = FormArgs {
            file: self.file.clone(),
            text,
            edits,
        };
        let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_FORM, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await.map_err(|e| error_text(&e));
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        })
        .detach();
    }

    /// Re-reads the model from the draft text.
    fn decode(&mut self, cx: &mut Context<Self>) {
        let text = self.draft.draft().clone();
        self.decoded = Some(text.clone());
        self.ask_form(text.clone(), Vec::new(), cx, move |this, result, cx| {
            if *this.draft.draft() != text {
                return;
            }
            match result {
                Ok(result) => {
                    this.problem = result.problem;
                    if !result.value.is_null() {
                        this.baseline.clone_from(&result.value);
                        this.model = result.value;
                    }
                }
                Err(message) => this.problem = Some(problem_of(message)),
            }
            cx.notify();
        });
    }

    /// Writes one key of the model; the text follows once the typing pauses.
    pub(super) fn set(&mut self, path: &[&str], value: Option<Json>, cx: &mut Context<Self>) {
        put(&mut self.model, path, value);
        self.apply.call(cx, Self::apply_model);
        cx.notify();
    }

    /// Sends the model's edits to the draft text, one call at a time.
    fn apply_model(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.queue.queue() {
            return;
        }
        let edits = diff(LEAVES, &self.baseline, &self.model);
        if edits.is_empty() {
            self.finish_apply(cx);
            return;
        }
        self.queue.sent();
        let sent = self.model.clone();
        let text = self.draft.draft().clone();
        self.ask_form(text, edits, cx, move |this, result, cx| {
            this.queue.answered();
            match result {
                Ok(result) => {
                    this.decoded = Some(result.text.clone());
                    this.draft.edit(result.text);
                    this.problem = result.problem;
                    this.baseline = if result.value.is_null() {
                        sent
                    } else {
                        result.value
                    };
                }
                Err(message) => {
                    this.problem = Some(problem_of(message));
                    // Text typed during the failed call still has to be sent.
                    if this.queue.take_again() {
                        this.apply_model(cx);
                    } else {
                        this.queue.drop_save();
                    }
                    cx.notify();
                    return;
                }
            }
            if this.queue.take_again() {
                this.apply_model(cx);
            } else {
                this.finish_apply(cx);
            }
            cx.notify();
        });
    }

    fn finish_apply(&mut self, cx: &mut Context<Self>) {
        if self.queue.take_save() && self.problem.is_none() {
            self.commit(cx);
        }
    }

    /// The file first, then the typed secrets; secrets alone leave the file as it is.
    fn commit(&mut self, cx: &mut Context<Self>) {
        if self.draft.dirty() {
            self.write(cx);
        } else {
            self.flush_secrets(cx);
        }
    }

    /// The typed secrets whose param is still a secret text.
    fn live_secrets(&self) -> BTreeMap<String, Option<String>> {
        let live: Vec<String> = run_model::list_at(&self.model, &["params"])
            .iter()
            .filter(|p| {
                run_model::flag_at(p, &["secret"]) && run_model::text_at(p, &["type"]) == "text"
            })
            .map(|p| run_model::text_at(p, &["name"]))
            .collect();
        self.secrets
            .iter()
            .filter(|(name, _)| live.contains(name))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }

    fn can_save(&self) -> bool {
        let text = self.draft.dirty() && !(self.section != "yaml" && self.problem.is_some());
        !self.draft.saving() && (text || !self.live_secrets().is_empty())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save() {
            return;
        }
        if self.section == "yaml" {
            self.commit(cx);
        } else {
            // The form's last edit lands first.
            self.apply.cancel();
            self.queue.save_after();
            self.apply_model(cx);
        }
    }

    fn write(&mut self, cx: &mut Context<Self>) {
        let file = self.file.clone();
        let app = cx.to_async();
        self.draft.save(
            cx,
            |this| &mut this.draft,
            move |text, base_hash| async move {
                let args = SaveFileArgs {
                    file,
                    text,
                    base_hash,
                };
                let call =
                    app.update(|cx| client::call(b::CUSTOM_SCRIPTS_SERVICE_SAVE_FILE, (args,), cx));
                let saved = call.wait().await?;
                app.update(|cx| publish_file(&saved, cx));
                Ok(saved.hash)
            },
            |this, cx| this.flush_secrets(cx),
        );
        cx.notify();
    }

    fn flush_secrets(&mut self, cx: &mut Context<Self>) {
        let values = self.live_secrets();
        let Some(id) = self.view(cx).map(|v| v.id.clone()) else {
            return;
        };
        if values.is_empty() || id.is_empty() {
            return;
        }
        let args = SetSecretsArgs { id, values };
        let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_SET_SECRETS, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => {
                        this.secrets.clear();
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

    /// Reads the file afresh, then drops the edits (`keep` false) or writes them over it.
    fn refetch(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let args = FileArgs {
            file: self.file.clone(),
        };
        let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_FILE, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(fresh) => {
                        publish_file(&fresh, cx);
                        let source = Source {
                            value: fresh.text,
                            hash: fresh.hash,
                        };
                        if keep {
                            this.draft.overwrite(&source);
                            this.draft.clear_error();
                            this.write(cx);
                        } else {
                            this.draft.reset_to(Some(&source));
                            this.show_draft(window, cx);
                            this.decode(cx);
                        }
                    }
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.view(cx).map(|v| Source {
            value: v.text.clone(),
            hash: v.hash.clone(),
        });
        self.draft.reset_to(source.as_ref());
        self.secrets.clear();
        self.apply.cancel();
        self.show_draft(window, cx);
        self.decode(cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        close::<Self>(&self.dialogs, cx);
    }

    fn show_section(&mut self, section: &'static str, cx: &mut Context<Self>) {
        self.section = section;
        if section != "yaml" && self.decoded.as_deref() != Some(self.draft.draft().as_str()) {
            self.reread.cancel();
            self.decode(cx);
        }
        cx.notify();
    }

    fn sections(&self) -> Vec<&'static str> {
        let smart = is_smart(&self.model);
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
        let server = self.problem.as_ref().is_some_and(|p| {
            !p.path.is_empty() && pointers(section).iter().any(|c| covers(&p.path, c))
        });
        let client = match section {
            "smart" => usize::from(run_model::budget_error(&self.model, cx).is_some()),
            "params" => run_model::param_errors(&self.model, cx)
                .iter()
                .map(Vec::len)
                .sum(),
            "schedule" => {
                usize::from(run_model::cron_error(&self.model, cx).is_some())
                    + usize::from(self.fires.error.is_some())
            }
            _ => 0,
        };
        usize::from(server) + client
    }

    /// The problem message naming `pointer` or a key under it.
    pub(super) fn error_for(&self, pointer: &str) -> Option<String> {
        self.problem
            .as_ref()
            .filter(|p| !p.path.is_empty() && covers(&p.path, pointer))
            .map(|p| p.message.clone())
    }

    fn unclaimed(&self) -> Option<&Problem> {
        let sections = self.sections();
        self.problem.as_ref().filter(|p| {
            !sections
                .iter()
                .flat_map(|s| pointers(s))
                .any(|c| !p.path.is_empty() && covers(&p.path, c))
        })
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
        let mut badges = row();
        for &id in &sections {
            let count = self.error_count(id, cx);
            if count > 0 {
                badges = badges.child(mark(
                    format!("run-file-tab-{id}-errors"),
                    div()
                        .text_color(colours::ERROR.hsla())
                        .child(text(count.to_string())),
                ));
            }
        }
        row().child(bar).child(badges).into_any_element()
    }

    /// "Can't be read", for the file's own problem unless the form already shows it.
    fn unreadable(&self, on_form: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = self.view(cx)?.problem.as_ref()?;
        if on_form
            && self
                .unclaimed()
                .is_some_and(|p| p.line == found.line && p.message == found.message)
        {
            return None;
        }
        let mut body = row().child(text(t(cx, common::CONFIG_FORM_UNREADABLE_STATUS, &[])));
        if on_form {
            body = body.child(yaml_button("config-file-problem-show-yaml", cx));
        }
        Some(
            mark(
                "config-file-problem",
                alert(AlertVariant::Error).child(body),
            )
            .into_any_element(),
        )
    }

    fn form_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        out.extend(self.unreadable(true, cx));
        if let Some(problem) = self.unclaimed() {
            let words = t(
                cx,
                common::CONFIG_FORM_PROBLEM_STATUS,
                &[
                    ("line", problem.line.into()),
                    ("message", problem.message.clone().into()),
                ],
            );
            let body = row()
                .child(text(words))
                .child(yaml_button("run-file-problem-show-yaml", cx));
            out.push(
                mark("run-file-problem", alert(AlertVariant::Error).child(body)).into_any_element(),
            );
        }
        if self.model.is_object() {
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

    fn load_error(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let failed = self
            .stored
            .as_ref()
            .and_then(|q| q.state(cx).error)
            .map(error_text)?;
        let retry = action_button("query-retry")
            .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .on_press(|_, cx| {
                client::invalidate(&Prefix::method(b::CUSTOM_SCRIPTS_SERVICE_FILE), cx);
            });
        let body = row().child(text(failed)).child(retry);
        Some(mark("run-file-error", alert(AlertVariant::Error).child(body)).into_any_element())
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.view(cx) else {
            return self.load_error(cx).into_iter().collect();
        };
        let (last_good, editable) = (view.last_good, view.editable);
        let mut out = Vec::new();
        if last_good {
            out.push(
                mark(
                    "run-file-last-good",
                    div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                        cx,
                        msg::FILE_LAST_GOOD_HINT,
                        &[],
                    ))),
                )
                .into_any_element(),
            );
        }
        if !editable {
            out.extend(self.unreadable(false, cx));
            out.push(
                mark(
                    "run-file-read-only",
                    div().child(text(t(cx, common::CONTENT_READ_ONLY_HINT, &[]))),
                )
                .into_any_element(),
            );
        } else {
            out.push(self.tab_bar(cx));
            if self.section == "yaml" {
                out.extend(self.unreadable(false, cx));
                out.push(
                    mark(
                        "run-file-text",
                        div().w_full().h(px(288.0)).child(self.editor.clone()),
                    )
                    .into_any_element(),
                );
                out.extend(self.secrets_section(window, cx));
            } else {
                out.extend(self.form_body(window, cx));
            }
        }
        if let Some(error) = self
            .draft
            .save_error()
            .map(str::to_owned)
            .or(self.error.clone())
        {
            let mut bar = save_error("run-file", error);
            if self.draft.conflict() {
                let (reload, overwrite) = (cx.weak_entity(), cx.weak_entity());
                bar = bar.conflict(
                    t(cx, common::ACTION_REFRESH_LABEL, &[]),
                    move |window, cx| {
                        reload
                            .update(cx, |this, cx| this.refetch(false, window, cx))
                            .ok();
                    },
                    t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
                    move |window, cx| {
                        overwrite
                            .update(cx, |this, cx| this.refetch(true, window, cx))
                            .ok();
                    },
                );
            }
            out.push(bar.into_any_element());
        }
        out
    }
}

fn yaml_button(testid: &'static str, cx: &mut Context<FileDialog>) -> AnyElement {
    let weak = cx.weak_entity();
    action_button(testid)
        .label(t(cx, common::CONFIG_FORM_SHOW_YAML_LABEL, &[]))
        .variant(ButtonVariant::Link)
        .on_press(move |_, cx| {
            weak.update(cx, |this, cx| this.show_section("yaml", cx))
                .ok();
        })
        .into_any_element()
}

fn problem_of(message: String) -> Problem {
    Problem {
        message,
        ..Problem::default()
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
        let (close, asked, discard, save) = (
            cx.weak_entity(),
            cx.weak_entity(),
            cx.weak_entity(),
            cx.weak_entity(),
        );
        let mut surface = dialog(
            "run-file-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("run-file-close")
        .size(DialogSize::Xxl)
        .fixed_height(true)
        .dirty(self.draft.dirty())
        .top(self.top)
        .keep_on_outside_click()
        .on_close(move |_, cx| {
            close.update(cx, |this, cx| this.close(cx)).ok();
        })
        .on_discard(move |window, cx| {
            let view = asked.clone();
            ask_discard(window, cx, move |cx| {
                view.update(cx, |this, cx| this.close(cx)).ok();
            });
        });
        if is_smart(&self.model) {
            surface = surface.body(mark("script-ai-badge", icon("sparkle").size(12.0)));
        }
        for child in body {
            surface = surface.body(div().px(px(lengths::S_1)).child(child));
        }
        surface
            .footer(
                action_button("run-file-discard")
                    .label(t(cx, common::ACTION_DISCARD_LABEL, &[]))
                    .variant(ButtonVariant::Dialog)
                    .size(ButtonSize::KiraLg)
                    .disabled(!self.draft.dirty())
                    .on_press(move |window, cx| {
                        discard.update(cx, |this, cx| this.discard(window, cx)).ok();
                    }),
            )
            .footer(
                action_button("run-file-save")
                    .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                    .variant(ButtonVariant::DialogPrimary)
                    .size(ButtonSize::KiraLg)
                    .disabled(!self.can_save())
                    .pending(self.draft.saving())
                    .on_press(move |_, cx| {
                        save.update(cx, |this, cx| this.save(cx)).ok();
                    }),
            )
    }
}

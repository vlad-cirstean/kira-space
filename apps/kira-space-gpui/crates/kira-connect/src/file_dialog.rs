//! One connection file as a form and as YAML over one draft. Save sends the hash the text was read
//! with; a file changed elsewhere is refused.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Render, SharedString, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::dialogs::confirm::{Choice, ConfirmDialog, Question, Tone};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_editor::{
    Diagnostic, Diagnostics, Editor, EditorEvent, EditorLanguage, EditorOptions, Severity,
};
use kira_i18n::format::{count, system_locale};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::Connections;
use kira_studio::connections::mcp::{TIMEOUT_DEFAULT, TIMEOUT_MAX};
use kira_ui::timer::Debounce;
use kira_wire::Json;
use kira_wire::bridge::{
    CONNECTION_CONFIG_SERVICE_DELETE_FILE, CONNECTION_CONFIG_SERVICE_FILE,
    CONNECTION_CONFIG_SERVICE_FORM, CONNECTION_CONFIG_SERVICE_SAVE_FILE,
    CONNECTION_CONFIG_SERVICE_SET_SECRET, CONNECTION_CONFIG_SERVICE_VIEW, CONNECTIONS_SERVICE_TEST,
    ConnectionFileArgs, ConnectionFormArgs, ConnectionSaveFileArgs, ConnectionSecretArgs,
    ConnectionsIdArgs,
};
use kira_wire::configfs::{Edit, FormResult, Problem};
use kira_wire::connfiles::{FileDetail, View};
use kira_wire::dbmcp::TablesListing;

use crate::config_form::{CONNECTION_LEAVES, covers, diff};
use crate::dialogs::{Dialogs, Layered};
use crate::file_secrets::{SecretField, SecretKind, secret_name};
use crate::listing::{Listed, Memo};
use crate::mcp_tables;
use crate::privacy_tab::PrivacyView;

/// How long a form or text change rests before the server reads it.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    General,
    Advanced,
    Preconnect,
    Mcp,
    Privacy,
    Yaml,
}

impl Section {
    pub(crate) const ALL: [Self; 6] = [
        Self::General,
        Self::Advanced,
        Self::Preconnect,
        Self::Mcp,
        Self::Privacy,
        Self::Yaml,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Advanced => "advanced",
            Self::Preconnect => "preconnect",
            Self::Mcp => "mcp",
            Self::Privacy => "privacy",
            Self::Yaml => "yaml",
        }
    }

    /// The JSON pointers the tab shows errors for.
    pub(crate) fn pointers(self) -> &'static [&'static str] {
        match self {
            Self::General => &[
                "/name",
                "/kind",
                "/color",
                "/mode",
                "/host",
                "/port",
                "/database",
                "/username",
                "/password",
                "/uri",
            ],
            Self::Advanced => &[
                "/read_only",
                "/auto_explain",
                "/throttle_per_sec",
                "/explain_threshold_rows",
            ],
            Self::Preconnect => &["/preconnect"],
            Self::Mcp => &["/mcp"],
            Self::Privacy => &["/masks"],
            Self::Yaml => &[],
        }
    }
}

/// The text inputs of the form, one per typed leaf.
pub(crate) struct Inputs {
    pub(crate) name: Entity<InputState>,
    pub(crate) host: Entity<InputState>,
    pub(crate) port: Entity<InputState>,
    pub(crate) database: Entity<InputState>,
    pub(crate) username: Entity<InputState>,
    pub(crate) threshold: Entity<InputState>,
    pub(crate) throttle: Entity<InputState>,
    pub(crate) delay: Entity<InputState>,
    pub(crate) command: Entity<TextareaState>,
    pub(crate) timeout: Entity<InputState>,
    pub(crate) description: Entity<TextareaState>,
}

#[derive(Clone, Copy)]
enum Typed {
    Name,
    Host,
    Port,
    Database,
    Username,
    Threshold,
    Throttle,
    Delay,
    Timeout,
}

/// As many characters of the MCP description as the web field takes.
const DESCRIPTION_MAX: usize = 1000;

/// The number a missing leaf stands for; `None` when no number does.
fn absent_number(path: &[&str]) -> Option<f64> {
    match path {
        ["mcp", "statement_timeout_sec"] => Some(TIMEOUT_DEFAULT),
        ["explain_threshold_rows"] => None,
        _ => Some(0.0),
    }
}

/// What the model says, as typed.
#[derive(Default)]
pub(crate) struct Form {
    pub(crate) model: Json,
    /// Moves with every change of the model.
    pub(crate) revision: u64,
    baseline: Json,
    /// The problem of the draft text.
    pub(crate) problem: Option<Problem>,
    /// Draft text that does not decode: the form has nothing to show.
    pub(crate) undecodable: bool,
    /// The inputs lag the model.
    pub(crate) stale: bool,
    applying: bool,
    again: bool,
    decodes: u64,
}

pub(crate) struct FileDialog {
    dialogs: Entity<Dialogs>,
    pub(crate) connections: Entity<Connections>,
    pub(crate) confirm: Option<Entity<ConfirmDialog>>,
    pub(crate) file: String,
    query: Option<Query<FileDetail>>,
    view: Option<Query<View>>,
    pub(crate) draft: GuardedDraft<String>,
    /// The hash and text last taken from the query.
    seen: Option<(String, String)>,
    /// The kind and name of each secret the store holds.
    stored: Vec<(String, String)>,
    pub(crate) form: Form,
    /// Whether a model is there to show.
    pub(crate) loaded: bool,
    pub(crate) section: Section,
    /// The engine grid stands in for the General tab.
    pub(crate) picking: bool,
    pub(crate) search: Entity<InputState>,
    pub(crate) inputs: Inputs,
    pub(crate) password: SecretField,
    pub(crate) uri: SecretField,
    pub(crate) editor: Entity<Editor>,
    pub(crate) tables: Listed<TablesListing>,
    pub(crate) tables_memo: Memo<mcp_tables::DerivedKey, mcp_tables::Derived>,
    pub(crate) privacy: PrivacyView,
    /// The text the editor and the draft last agreed on.
    in_editor: String,
    /// The draft problem the editor marks.
    marked: Option<Problem>,
    /// Save waits for the form's edits to reach the text.
    save_after_apply: bool,
    pub(crate) flush: AsyncAction,
    pub(crate) lifecycle: AsyncAction,
    pub(crate) test: AsyncAction,
    pub(crate) tested: Option<(bool, String)>,
    apply_wait: Debounce<Self>,
    decode_wait: Debounce<Self>,
    pub(crate) top: bool,
    _subscriptions: Vec<Subscription>,
}

impl FileDialog {
    pub(crate) fn new(
        dialogs: Entity<Dialogs>,
        confirm: Option<Entity<ConfirmDialog>>,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = (ConnectionFileArgs { file: file.clone() },);
        let query = Key::new(CONNECTION_CONFIG_SERVICE_FILE, &args)
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let view = Key::new(CONNECTION_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions = Vec::new();
        subscriptions.extend(query.as_ref().map(|q| q.observe(cx)));
        subscriptions.extend(view.as_ref().map(|q| q.observe(cx)));
        let inputs = Self::inputs(&mut subscriptions, window, cx);
        let password = SecretField::new(window, cx);
        let uri = SecretField::new(window, cx);
        for (kind, field) in [(SecretKind::Password, &password), (SecretKind::Uri, &uri)] {
            subscriptions.push(cx.subscribe(
                &field.input,
                move |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.typed_secret(kind, cx);
                    }
                },
            ));
        }
        let options = EditorOptions {
            language: EditorLanguage::Yaml,
            label: t(cx, studio::CONNECTIONS_FILE_FIELD_ARIA, &[]).into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, String::new(), window, cx);
        subscriptions.push(
            cx.subscribe(&editor, |this, editor, event: &EditorEvent, cx| {
                if *event == EditorEvent::Changed {
                    let text = editor.read(cx).text(cx).to_string();
                    this.in_editor.clone_from(&text);
                    this.draft.edit(text);
                    this.decode_wait.call(cx, Self::decode);
                    cx.notify();
                }
            }),
        );
        subscriptions.push(cx.observe_self(|this, cx| this.follow(cx)));
        let search = cx.new(|cx| InputState::new(window, cx));
        subscriptions.push(cx.observe(&search, |_, _, cx| cx.notify()));
        let tables = Listed::new(&mut subscriptions, window, cx);
        let privacy = PrivacyView::new(&mut subscriptions, window, cx);
        let mut dialog = Self {
            dialogs,
            connections: Connections::shared(cx),
            confirm,
            file,
            query,
            view,
            draft: GuardedDraft::new(String::new()),
            seen: None,
            stored: Vec::new(),
            form: Form::default(),
            loaded: false,
            section: Section::General,
            picking: false,
            search,
            inputs,
            password,
            uri,
            editor,
            tables,
            tables_memo: Memo::default(),
            privacy,
            in_editor: String::new(),
            marked: None,
            save_after_apply: false,
            flush: AsyncAction::default(),
            lifecycle: AsyncAction::default(),
            test: AsyncAction::default(),
            tested: None,
            apply_wait: Debounce::new(PREVIEW_DELAY),
            decode_wait: Debounce::new(PREVIEW_DELAY),
            top: true,
            _subscriptions: subscriptions,
        };
        dialog.follow(cx);
        dialog
    }

    fn inputs(
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Inputs {
        let mut input = |typed: Typed| {
            let state = cx.new(|cx| InputState::new(window, cx));
            subscriptions.push(
                cx.subscribe(&state, move |this, state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = state.read(cx).value();
                        this.typed_leaf(typed, &value, cx);
                    }
                }),
            );
            state
        };
        let (name, host, port, database) = (
            input(Typed::Name),
            input(Typed::Host),
            input(Typed::Port),
            input(Typed::Database),
        );
        let (username, threshold, throttle, delay) = (
            input(Typed::Username),
            input(Typed::Threshold),
            input(Typed::Throttle),
            input(Typed::Delay),
        );
        // The bounds stop the step buttons; typing past them shows the range error.
        let timeout = input(Typed::Timeout);
        timeout.update(cx, |state, cx| {
            state.set_min(Some(0.0), window, cx);
            state.set_max(Some(TIMEOUT_MAX), window, cx);
        });
        let command = cx.new(|cx| TextareaState::new(window, cx));
        subscriptions.push(
            cx.subscribe(&command, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value();
                    this.set_command(&value, cx);
                }
            }),
        );
        let description = cx.new(|cx| TextareaState::new(window, cx));
        subscriptions.push(cx.subscribe_in(
            &description,
            window,
            |this, state, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let value = state.read(cx).value();
                if value.chars().count() > DESCRIPTION_MAX {
                    let cut: String = value.chars().take(DESCRIPTION_MAX).collect();
                    state.update(cx, |state, cx| state.set_value(cut.clone(), window, cx));
                    this.set_description(&cut, cx);
                } else {
                    this.set_description(&value, cx);
                }
            },
        ));
        Inputs {
            timeout,
            description,
            name,
            host,
            port,
            database,
            username,
            threshold,
            throttle,
            delay,
            command,
        }
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.dialogs.update(cx, |d, cx| d.close_file(cx));
    }

    pub(crate) fn detail<'a>(&'a self, cx: &'a gpui::App) -> Option<&'a FileDetail> {
        self.query.as_ref()?.state(cx).data
    }

    pub(crate) fn load_error(&self, cx: &gpui::App) -> Option<String> {
        self.query.as_ref()?.state(cx).error.map(error_text)
    }

    pub(crate) fn storage_available(&self, cx: &gpui::App) -> bool {
        self.view
            .as_ref()
            .and_then(|v| v.state(cx).data)
            .is_some_and(|v| v.storage.available)
    }

    pub(crate) fn connection_id(&self, cx: &gpui::App) -> Option<String> {
        self.detail(cx)
            .map(|d| d.id.clone())
            .filter(|id| !id.is_empty())
    }

    pub(crate) fn stem(&self) -> &str {
        self.file.strip_suffix(".yaml").unwrap_or(&self.file)
    }

    pub(crate) fn name(&self, cx: &gpui::App) -> String {
        let id = self.connection_id(cx).unwrap_or_default();
        self.connections
            .read(cx)
            .record(&id)
            .map_or_else(|| self.stem().to_owned(), |r| r.name.clone())
    }

    pub(crate) fn secret(&mut self, kind: SecretKind) -> &mut SecretField {
        match kind {
            SecretKind::Password => &mut self.password,
            SecretKind::Uri => &mut self.uri,
        }
    }

    pub(crate) fn secret_ref(&self, kind: SecretKind) -> &SecretField {
        match kind {
            SecretKind::Password => &self.password,
            SecretKind::Uri => &self.uri,
        }
    }

    /// Whether the store holds a value under the name the file points at.
    pub(crate) fn saved_secret(&self, kind: SecretKind) -> bool {
        secret_name(self.text_of(&[kind.key()])).is_some_and(|name| {
            self.stored
                .iter()
                .any(|(k, n)| k == kind.key() && n == name)
        })
    }

    pub(crate) fn leaf_of(&self, path: &[&str]) -> Option<&Json> {
        path.iter()
            .try_fold(&self.form.model, |at, key| at.get(*key))
    }

    pub(crate) fn text_of(&self, path: &[&str]) -> &str {
        self.leaf_of(path)
            .and_then(Json::as_str)
            .unwrap_or_default()
    }

    pub(crate) fn number_of(&self, path: &[&str]) -> Option<f64> {
        self.leaf_of(path).and_then(Json::as_f64)
    }

    pub(crate) fn optional_flag(&self, path: &[&str]) -> Option<bool> {
        self.leaf_of(path).and_then(Json::as_bool)
    }

    pub(crate) fn flag_of(&self, path: &[&str]) -> bool {
        self.optional_flag(path).unwrap_or(false)
    }

    pub(crate) fn pointer_error(&self, pointer: &str) -> Option<&str> {
        self.form
            .problem
            .as_ref()
            .filter(|p| covers(&p.path, pointer))
            .map(|p| p.message.as_str())
    }

    /// The draft's problem that no tab claims.
    pub(crate) fn unclaimed(&self) -> Option<&Problem> {
        self.form.problem.as_ref().filter(|p| {
            !Section::ALL
                .iter()
                .flat_map(|s| s.pointers())
                .any(|claimed| covers(&p.path, claimed))
        })
    }

    pub(crate) fn typed_any(&self, cx: &gpui::App) -> bool {
        self.password.typed(cx).is_some() || self.uri.typed(cx).is_some()
    }

    pub(crate) fn saving(&self) -> bool {
        self.draft.saving() || self.flush.pending() || self.save_after_apply
    }

    pub(crate) fn can_save(&self, cx: &gpui::App) -> bool {
        let blocked = self.section != Section::Yaml && self.form.problem.is_some();
        !self.saving() && ((self.draft.dirty() && !blocked) || self.typed_any(cx))
    }

    /// Takes the file in as the query reads it, unless the user has edits.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = self.detail(cx) else {
            return;
        };
        let seen = (detail.hash.clone(), detail.text.clone());
        let stored: Vec<(String, String)> = detail
            .secrets
            .iter()
            .filter(|s| s.set)
            .map(|s| (s.kind.clone(), s.name.clone()))
            .collect();
        if stored != self.stored {
            self.stored = stored;
            cx.notify();
        }
        if self.seen.as_ref() == Some(&seen) || self.draft.dirty() {
            return;
        }
        let source = Source {
            value: seen.1.clone(),
            hash: seen.0.clone(),
        };
        self.seen = Some(seen);
        self.draft.follow(Some(&source));
        self.decode(cx);
    }

    fn form_call(
        &self,
        text: String,
        edits: Vec<Edit>,
        cx: &gpui::App,
    ) -> client::Call<FormResult> {
        let args = ConnectionFormArgs {
            file: self.file.clone(),
            text,
            edits,
        };
        client::call(CONNECTION_CONFIG_SERVICE_FORM, (args,), cx)
    }

    fn form_failed(&mut self, message: String) {
        self.form.problem = Some(Problem {
            message,
            ..Problem::default()
        });
    }

    /// Re-reads the model from the draft text.
    pub(crate) fn decode(&mut self, cx: &mut Context<Self>) {
        self.form.decodes += 1;
        let mine = self.form.decodes;
        let text = self.draft.draft().clone();
        let call = self.form_call(text.clone(), Vec::new(), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if this.form.decodes != mine || *this.draft.draft() != text {
                    return;
                }
                match result {
                    Ok(result) => {
                        this.form.undecodable = result.problem.is_some();
                        this.form.problem = result.problem;
                        if !result.value.is_null() {
                            this.form.baseline = result.value.clone();
                            this.form.model = result.value;
                            this.form.revision += 1;
                            this.form.stale = true;
                            this.loaded = true;
                        }
                    }
                    Err(error) => {
                        this.form.undecodable = true;
                        this.form_failed(error_text(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Sends the model's changes into the text, one call at a time.
    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.form.applying {
            self.form.again = true;
            return;
        }
        let edits = diff(CONNECTION_LEAVES, &self.form.baseline, &self.form.model);
        if edits.is_empty() {
            self.applied(cx);
            return;
        }
        self.form.applying = true;
        let call = self.form_call(self.draft.draft().clone(), edits, cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                this.form.applying = false;
                match result {
                    Ok(result) => {
                        this.draft.edit(result.text);
                        this.form.problem = result.problem;
                        if !result.value.is_null() {
                            this.form.baseline = result.value;
                        }
                    }
                    Err(error) => {
                        this.form_failed(error_text(&error));
                        this.form.again = false;
                    }
                }
                if std::mem::take(&mut this.form.again) {
                    this.apply(cx);
                } else {
                    this.applied(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn applied(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.save_after_apply)
            && (self.section == Section::Yaml || self.form.problem.is_none())
        {
            self.write(cx);
        }
        cx.notify();
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        if self.section == Section::Yaml {
            self.write(cx);
        } else {
            self.save_after_apply = true;
            self.apply(cx);
        }
        cx.notify();
    }

    fn write(&mut self, cx: &mut Context<Self>) {
        if !self.draft.dirty() {
            self.flush_secrets(cx);
            return;
        }
        let args = ConnectionSaveFileArgs {
            file: self.file.clone(),
            text: self.draft.draft().clone(),
            base_hash: self
                .seen
                .as_ref()
                .map(|(hash, _)| hash.clone())
                .unwrap_or_default(),
        };
        let call = client::call(CONNECTION_CONFIG_SERVICE_SAVE_FILE, (args,), cx);
        let written: std::rc::Rc<std::cell::RefCell<Option<FileDetail>>> = Default::default();
        let kept = written.clone();
        self.draft.save(
            cx,
            |this| &mut this.draft,
            move |_, _| async move {
                call.wait().await.map(|detail| {
                    let hash = detail.hash.clone();
                    *kept.borrow_mut() = Some(detail);
                    hash
                })
            },
            move |this, cx| {
                if let Some(detail) = written.borrow_mut().take() {
                    this.adopt_saved(detail, cx);
                }
                this.flush_secrets(cx);
            },
        );
    }

    fn adopt_saved(&mut self, detail: FileDetail, cx: &mut Context<Self>) {
        self.seen = Some((detail.hash.clone(), detail.text.clone()));
        let args = (ConnectionFileArgs {
            file: self.file.clone(),
        },);
        if let Ok(key) = Key::new(CONNECTION_CONFIG_SERVICE_FILE, &args) {
            client::set(&key, detail, cx);
        }
        client::invalidate(&Prefix::method(CONNECTION_CONFIG_SERVICE_VIEW), cx);
    }

    /// Writes the typed password and URI to the store; the file only names them.
    fn flush_secrets(&mut self, cx: &mut Context<Self>) {
        let mut kinds = Vec::new();
        let mut calls = Vec::new();
        for kind in SecretKind::ALL {
            let Some(value) = self.secret_ref(kind).typed(cx) else {
                continue;
            };
            let Some(name) = secret_name(self.text_of(&[kind.key()])) else {
                continue;
            };
            let args = ConnectionSecretArgs {
                kind: kind.key().to_owned(),
                name: name.to_owned(),
                value,
            };
            kinds.push(kind);
            calls.push(client::call(
                CONNECTION_CONFIG_SERVICE_SET_SECRET,
                (args,),
                cx,
            ));
        }
        if calls.is_empty() {
            return;
        }
        self.flush.run(
            cx,
            |this| &mut this.flush,
            |_| async move {
                for call in calls {
                    call.wait().await?;
                }
                Ok(())
            },
            move |(), this, cx| {
                for &kind in &kinds {
                    this.secret(kind).written = true;
                }
                client::invalidate(&Prefix::service("ConnectionConfigService"), cx);
            },
        );
    }

    fn take_source(&mut self, source: &Source<String>) {
        self.seen = Some((source.hash.clone(), source.value.clone()));
    }

    pub(crate) fn discard(&mut self, cx: &mut Context<Self>) {
        let source = self.detail(cx).map(|d| Source {
            value: d.text.clone(),
            hash: d.hash.clone(),
        });
        self.draft.reset_to(source.as_ref());
        if let Some(source) = &source {
            self.take_source(source);
        }
        self.save_after_apply = false;
        self.decode(cx);
        cx.notify();
    }

    /// Reads the file again: `keep` writes the typed draft over it, else the fresh text replaces
    /// the draft.
    pub(crate) fn refetch(&mut self, keep: bool, cx: &mut Context<Self>) {
        let args = (ConnectionFileArgs {
            file: self.file.clone(),
        },);
        let call = client::call(CONNECTION_CONFIG_SERVICE_FILE, args, cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(detail) => {
                        let source = Source {
                            value: detail.text,
                            hash: detail.hash,
                        };
                        this.take_source(&source);
                        if keep {
                            this.draft.clear_error();
                            this.draft.overwrite(&source);
                            this.write(cx);
                        } else {
                            this.draft.reset_to(Some(&source));
                            this.decode(cx);
                        }
                    }
                    Err(error) => this.lifecycle.fail(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.section, section);
        if was == section {
            return;
        }
        if section == Section::Yaml {
            self.apply(cx);
        } else if was == Section::Yaml {
            self.decode(cx);
        }
        cx.notify();
    }

    pub(crate) fn duplicate(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.connection_id(cx).filter(|_| !self.draft.dirty()) else {
            return;
        };
        let copy = self.connections.update(cx, |c, cx| c.duplicate(&id, cx));
        self.lifecycle.run(
            cx,
            |this| &mut this.lifecycle,
            |_| copy,
            |created, this, cx| {
                this.dialogs
                    .update(cx, |d, cx| d.open_file(&created.file, cx));
            },
        );
    }

    /// Asks, then runs `then` on a yes.
    pub(crate) fn confirm_then(
        &mut self,
        question: Question,
        then: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.confirm.clone() else {
            return;
        };
        let this = cx.entity().downgrade();
        let answer = move |choice: Choice, cx: &mut gpui::App| {
            if choice == Choice::Confirm {
                // The confirm dialog is mid-update here.
                cx.defer(move |cx| {
                    this.update(cx, then).ok();
                });
            }
        };
        dialog.update(cx, |d, cx| d.ask(question, answer, cx));
    }

    pub(crate) fn ask_delete(&mut self, cx: &mut Context<Self>) {
        let name = self.name(cx);
        let body = t(
            cx,
            studio::PROJECT_DELETE_CONNECTION_CONFIRM_BODY,
            &[("name", name.into())],
        );
        let question = danger_question(
            t(cx, studio::PROJECT_DELETE_CONNECTION_CONFIRM_TITLE, &[]),
            format!("{body} {}", t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[])),
            t(cx, common::ACTION_DELETE_LABEL, &[]),
        );
        self.confirm_then(question, Self::delete, cx);
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let pending = match self.connection_id(cx) {
            Some(id) => self.connections.update(cx, |c, cx| c.delete(&id, cx)),
            None => {
                let args = (ConnectionFileArgs {
                    file: self.file.clone(),
                },);
                let call = client::call(CONNECTION_CONFIG_SERVICE_DELETE_FILE, args, cx);
                cx.spawn(async move |_, _| call.wait().await)
            }
        };
        self.lifecycle.run(
            cx,
            |this| &mut this.lifecycle,
            |_| pending,
            |(), this, cx| {
                client::invalidate(&Prefix::service("ConnectionConfigService"), cx);
                this.close(cx);
            },
        );
    }

    pub(crate) fn run_test(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.connection_id(cx).filter(|_| !self.draft.dirty()) else {
            return;
        };
        self.tested = None;
        let call = client::call(CONNECTIONS_SERVICE_TEST, (ConnectionsIdArgs { id },), cx);
        self.test.run(
            cx,
            |this| &mut this.test,
            |_| call.wait(),
            |result, this, _| {
                this.tested = Some(if result.ok {
                    (true, result.server_version.unwrap_or_default())
                } else {
                    (false, result.error.unwrap_or_default())
                });
            },
        );
    }

    fn typed_leaf(&mut self, typed: Typed, value: &str, cx: &mut Context<Self>) {
        let number = || -> Json {
            let n: f64 = value.trim().parse().unwrap_or(0.0);
            if n.fract() == 0.0 && n.abs() < 9e15 {
                Json::from(n as i64)
            } else {
                Json::from(n)
            }
        };
        let (path, next): (&[&str], Option<Json>) = match typed {
            Typed::Name => (&["name"], Some(value.into())),
            Typed::Host => (&["host"], Some(value.into())),
            Typed::Port => (&["port"], Some(number())),
            Typed::Database => (&["database"], Some(value.into())),
            Typed::Username => (&["username"], Some(value.into())),
            Typed::Throttle => (&["throttle_per_sec"], Some(number())),
            Typed::Threshold => (
                &["explain_threshold_rows"],
                value
                    .trim()
                    .split(['.', 'e'])
                    .next()
                    .and_then(|whole| whole.parse::<i64>().ok())
                    .map(Json::from),
            ),
            Typed::Timeout => {
                let value = value.trim().parse::<f64>().unwrap_or(TIMEOUT_DEFAULT);
                let next = if value.fract() == 0.0 && value.abs() < 9e15 {
                    Json::from(value as i64)
                } else {
                    Json::from(value)
                };
                (&["mcp", "statement_timeout_sec"], Some(next))
            }
            Typed::Delay => {
                if self.form.model.get("preconnect").is_none() {
                    return;
                }
                (&["preconnect", "delay_sec"], Some(number()))
            }
        };
        self.set_leaf(path, next, cx);
    }
    /// Writes one leaf of the model; `None` drops it. The shown value changes nothing.
    pub(crate) fn set_leaf(&mut self, path: &[&str], next: Option<Json>, cx: &mut Context<Self>) {
        // The form shows the last model that decoded: writing from it would overwrite the draft.
        if self.form.undecodable {
            return;
        }
        let Some((last, parents)) = path.split_last() else {
            return;
        };
        let unchanged = match (self.leaf_of(path), &next) {
            (None, None) => true,
            (None, Some(Json::String(text))) => text.is_empty(),
            (None, Some(n)) => {
                absent_number(path).is_some_and(|default| n.as_f64() == Some(default))
            }
            (Some(h), Some(n)) if h.is_number() && n.is_number() => h.as_f64() == n.as_f64(),
            (Some(h), Some(n)) => h == n,
            (Some(_), None) => false,
        };
        if unchanged {
            return;
        }
        let at = parents
            .iter()
            .fold(&mut self.form.model, |at, key| &mut at[*key]);
        match next {
            Some(value) => at[*last] = value,
            None => {
                if let Some(map) = at.as_object_mut() {
                    map.remove(*last);
                }
            }
        }
        self.form.revision += 1;
        self.apply_wait.call(cx, Self::apply);
        cx.notify();
    }

    fn set_description(&mut self, value: &str, cx: &mut Context<Self>) {
        self.set_leaf(&["mcp", "description"], Some(value.into()), cx);
    }

    fn set_command(&mut self, value: &str, cx: &mut Context<Self>) {
        if value.trim().is_empty() {
            self.set_leaf(&["preconnect"], None, cx);
        } else {
            self.set_leaf(&["preconnect", "command"], Some(value.into()), cx);
        }
    }

    /// A first typed value names the secret the file will point at.
    fn typed_secret(&mut self, kind: SecretKind, cx: &mut Context<Self>) {
        if self.secret_ref(kind).typed(cx).is_some() && self.text_of(&[kind.key()]).is_empty() {
            let reference = format!("${{secret:{}.{}}}", self.stem(), kind.key());
            self.set_leaf(&[kind.key()], Some(reference.into()), cx);
        }
        cx.notify();
    }

    /// Writes the model into the inputs after a decode, and empties the written secrets.
    fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for kind in SecretKind::ALL {
            if std::mem::take(&mut self.secret(kind).written) {
                self.secret(kind).clear(window, cx);
            }
        }
        for kind in SecretKind::ALL {
            self.placeholder_secret(kind, window, cx);
        }
        self.placeholder_threshold(window, cx);
        if !std::mem::take(&mut self.form.stale) {
            return;
        }
        let number = |v: Option<f64>| v.filter(|n| *n != 0.0).map(|n| n.to_string());
        let inputs = &self.inputs;
        let values: [(Entity<InputState>, String); 9] = [
            (inputs.name.clone(), self.text_of(&["name"]).to_owned()),
            (inputs.host.clone(), self.text_of(&["host"]).to_owned()),
            (
                inputs.port.clone(),
                number(self.number_of(&["port"])).unwrap_or_default(),
            ),
            (
                inputs.database.clone(),
                self.text_of(&["database"]).to_owned(),
            ),
            (
                inputs.username.clone(),
                self.text_of(&["username"]).to_owned(),
            ),
            (
                inputs.threshold.clone(),
                number(self.number_of(&["explain_threshold_rows"])).unwrap_or_default(),
            ),
            (
                inputs.throttle.clone(),
                self.number_of(&["throttle_per_sec"])
                    .unwrap_or(0.0)
                    .to_string(),
            ),
            (
                inputs.delay.clone(),
                self.number_of(&["preconnect", "delay_sec"])
                    .unwrap_or(0.0)
                    .to_string(),
            ),
            (inputs.timeout.clone(), self.timeout_value().to_string()),
        ];
        for (input, value) in values {
            if input.read(cx).value() != value.as_str() {
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
        for (area, path) in [
            (&self.inputs.command, ["preconnect", "command"]),
            (&self.inputs.description, ["mcp", "description"]),
        ] {
            let value = self.text_of(&path).to_owned();
            if area.read(cx).value() != value.as_str() {
                area.update(cx, |area, cx| area.set_value(value, window, cx));
            }
        }
    }

    /// An unset threshold shows the app's default.
    fn placeholder_threshold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = SettingsStore::get(cx).advanced.expensive_query_rows;
        let placeholder: SharedString = count(&system_locale(), rows).into();
        set_placeholder(&self.inputs.threshold, placeholder, window, cx);
    }

    /// An empty input says whether a value is already saved.
    fn placeholder_secret(
        &mut self,
        kind: SecretKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder: SharedString = if self.saved_secret(kind) {
            t(cx, common::SECRET_SAVED_PLACEHOLDER, &[]).into()
        } else {
            SharedString::default()
        };
        set_placeholder(&self.secret_ref(kind).input, placeholder, window, cx);
    }

    /// The YAML tab shows the draft, which form edits change.
    fn sync_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.section != Section::Yaml {
            return;
        }
        if self.marked != self.form.problem {
            self.marked.clone_from(&self.form.problem);
            let marks = Rc::new(Marks(self.marked.clone()));
            self.editor
                .update(cx, |editor, cx| editor.set_diagnostics(marks, cx));
        }
        // Only a draft that moved on its own is written: a render can come between a keystroke
        // and the editor's report of it.
        if *self.draft.draft() != self.in_editor {
            self.in_editor.clone_from(self.draft.draft());
            let text = self.in_editor.clone();
            self.editor
                .update(cx, |editor, cx| editor.set_text(text, window, cx));
        }
    }
}

/// The draft's problem as a mark on its line.
struct Marks(Option<Problem>);

impl Diagnostics for Marks {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic> {
        self.0
            .iter()
            .map(|problem| Diagnostic {
                range: line_span(text, problem.line),
                message: problem.message.clone(),
                severity: Severity::Error,
            })
            .collect()
    }
}

/// The bytes of the 1-based `line`; the last line for one past the end.
fn line_span(text: &str, line: i64) -> Range<usize> {
    let lines = usize::try_from(line.max(1)).unwrap_or(1);
    let mut end = 0;
    let mut span = 0..0;
    for each in text.split_inclusive('\n').take(lines) {
        span = end..end + each.trim_end_matches('\n').len();
        end += each.len();
    }
    span
}

fn set_placeholder(
    input: &Entity<InputState>,
    placeholder: SharedString,
    window: &mut Window,
    cx: &mut Context<FileDialog>,
) {
    if *input.read(cx).presentation().placeholder() != placeholder {
        input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
    }
}

pub(crate) fn danger_question(title: String, message: String, confirm_label: String) -> Question {
    Question {
        title,
        message,
        confirm_label,
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    }
}

impl Layered for FileDialog {
    fn top(&mut self) -> &mut bool {
        &mut self.top
    }
}

impl Render for FileDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_inputs(window, cx);
        self.sync_editor(window, cx);
        self.dialog_view(window, cx)
    }
}

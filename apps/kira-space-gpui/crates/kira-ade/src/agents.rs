//! The Agents page: the context and the settings file every agent Kira starts reads, the secrets
//! the settings reference, and what each provider receives.

use std::future::Future;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::confirm::{Choice, ConfirmDialog, Question, Tone};
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId};
use kira_core::text::t;
use kira_core::view::config_secrets::{
    ConfigSecrets, SecretChange, SecretList, SecretRow, SecretWrite,
};
use kira_core::view::overlays::OverlayRegistry;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::CallError;
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, save_error,
};
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{mark, text};
use kira_wire::{agentcfg, agentctx, bridge};

use crate::plan::shell::tab_button;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sub {
    Context,
    Settings,
}

/// What the pane reads of either file's view.
struct FileView {
    exists: bool,
    editable: bool,
    text: String,
    hash: String,
    max_bytes: usize,
    broken: bool,
    last_good: bool,
}

enum File {
    Context(Query<agentctx::View>),
    Settings {
        query: Query<agentcfg::View>,
        secrets: Entity<ConfigSecrets>,
        /// The shown provider's id; the first one until picked.
        provider: String,
    },
}

/// The read of one of the two files.
enum Read {
    Context(Key<[(); 0], agentctx::View>),
    Settings(Key<[(); 0], agentcfg::View>),
}

impl Read {
    fn of(sub: Sub) -> Result<Self, serde_json::Error> {
        Ok(match sub {
            Sub::Context => Self::Context(Key::new(bridge::AGENT_CONTEXT_SERVICE_GET, &[])?),
            Sub::Settings => Self::Settings(Key::new(bridge::AGENT_SETTINGS_SERVICE_GET, &[])?),
        })
    }
}

/// The settings' cache entry takes what a write answered.
fn put_settings(view: agentcfg::View, cx: &mut App) {
    if let Ok(key) = Key::new(bridge::AGENT_SETTINGS_SERVICE_GET, &[(); 0]) {
        client::set(&key, view, cx);
    }
}

fn put_context(view: agentctx::View, cx: &mut App) {
    if let Ok(key) = Key::new(bridge::AGENT_CONTEXT_SERVICE_GET, &[(); 0]) {
        client::set(&key, view, cx);
    }
}

fn secret_write() -> SecretWrite {
    Rc::new(|change, cx| {
        let call = match change {
            SecretChange::Set { name, mut value } => client::call(
                bridge::AGENT_SETTINGS_SERVICE_SET_SECRET,
                (agentcfg::SetSecretArgs {
                    name,
                    value: value.take(),
                },),
                cx,
            ),
            SecretChange::Delete { name } => client::call(
                bridge::AGENT_SETTINGS_SERVICE_DELETE_SECRET,
                (agentcfg::DeleteSecretArgs { name },),
                cx,
            ),
        };
        let cx = cx.to_async();
        Box::pin(async move {
            let view = call.wait().await?;
            cx.update(|cx| put_settings(view, cx));
            Ok(())
        })
    })
}

struct FilePane {
    file: File,
    draft: GuardedDraft<String>,
    editor: Entity<Editor>,
    /// The text the editor holds, so that only a draft that moved is written into it.
    in_editor: String,
    language: &'static str,
    save_key: Option<Registration>,
    _subscriptions: Vec<Subscription>,
}

impl FilePane {
    fn new(read: Read, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        let (file, language, label) = match read {
            Read::Context(key) => {
                let query = Query::new(&key, Keep::Idle, cx);
                subscriptions.push(query.observe(cx));
                (
                    File::Context(query),
                    EditorLanguage::Markdown,
                    space::ADE_CONTEXT_FIELD_ARIA,
                )
            }
            Read::Settings(key) => {
                let query = Query::new(&key, Keep::Idle, cx);
                subscriptions.push(query.observe(cx));
                let hint = t(
                    cx,
                    space::ADE_SETTINGS_SECRETS_HINT,
                    &[("ref", "${secret:name}".into())],
                );
                let secrets = cx.new(|cx| {
                    ConfigSecrets::new("ade-settings-secret", hint, secret_write(), window, cx)
                });
                (
                    File::Settings {
                        query,
                        secrets,
                        provider: String::new(),
                    },
                    EditorLanguage::Yaml,
                    space::ADE_SETTINGS_FIELD_ARIA,
                )
            }
        };
        let options = EditorOptions {
            language,
            label: t(cx, label, &[]).into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, String::new(), window, cx);
        subscriptions.push(cx.subscribe(
            &editor,
            |this: &mut Self, editor, event: &EditorEvent, cx| {
                if *event == EditorEvent::Changed {
                    this.in_editor = editor.read(cx).text(cx).to_string();
                    this.draft.edit(this.in_editor.clone());
                    cx.notify();
                }
            },
        ));
        Self {
            file,
            draft: GuardedDraft::new(String::new()),
            editor,
            in_editor: String::new(),
            language: language.id(),
            save_key: None,
            _subscriptions: subscriptions,
        }
    }

    fn view(&self, cx: &App) -> Option<FileView> {
        let bytes = |n: i64| usize::try_from(n).unwrap_or(0);
        match &self.file {
            File::Context(query) => query.state(cx).data.map(|v| FileView {
                exists: v.exists,
                editable: v.editable,
                text: v.text.clone(),
                hash: v.hash.clone(),
                max_bytes: bytes(v.max_bytes),
                broken: v.problem.is_some(),
                last_good: v.last_good,
            }),
            File::Settings { query, .. } => query.state(cx).data.map(|v| FileView {
                exists: v.exists,
                editable: v.editable,
                text: v.text.clone(),
                hash: v.hash.clone(),
                max_bytes: bytes(v.max_bytes),
                broken: v.problem.is_some(),
                last_good: v.last_good,
            }),
        }
    }

    fn over(&self, view: &FileView) -> bool {
        self.draft.draft().len() > view.max_bytes
    }

    fn can_save(&self, cx: &App) -> bool {
        self.draft.can_save() && self.view(cx).is_some_and(|v| !self.over(&v))
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        match &self.file {
            File::Context(_) => {
                let method = bridge::AGENT_CONTEXT_SERVICE_SAVE;
                let text = self.draft.draft().clone();
                self.write(
                    cx,
                    move |base_hash, cx| {
                        client::call(method, (agentctx::SaveArgs { text, base_hash },), cx).wait()
                    },
                    |v| v.hash.clone(),
                    put_context,
                );
            }
            File::Settings { .. } => {
                let method = bridge::AGENT_SETTINGS_SERVICE_SAVE;
                let text = self.draft.draft().clone();
                self.write(
                    cx,
                    move |base_hash, cx| {
                        client::call(method, (agentcfg::SaveArgs { text, base_hash },), cx).wait()
                    },
                    |v| v.hash.clone(),
                    put_settings,
                );
            }
        }
        cx.notify();
    }

    fn write<T: 'static, F>(
        &mut self,
        cx: &mut Context<Self>,
        send: impl FnOnce(String, &mut App) -> F,
        hash: fn(&T) -> String,
        store: impl FnOnce(T, &mut App) + 'static,
    ) where
        F: Future<Output = Result<T, CallError>> + 'static,
    {
        let written: Rc<std::cell::RefCell<Option<T>>> = Default::default();
        let kept = written.clone();
        // The base hash is the draft's own, handed to the call when it is made.
        let base = self.draft.base_hash().to_owned();
        let call = send(base, cx);
        self.draft.save(
            cx,
            |this| &mut this.draft,
            move |_, _| async move {
                call.await.map(|view| {
                    let next = hash(&view);
                    *kept.borrow_mut() = Some(view);
                    next
                })
            },
            move |_, cx| {
                if let Some(view) = written.borrow_mut().take() {
                    store(view, cx);
                }
            },
        );
    }

    /// Reads the file again: `keep` writes the typed draft over it, else the fresh text
    /// replaces it.
    fn reload(&mut self, keep: bool, cx: &mut Context<Self>) {
        let call = match &self.file {
            File::Context(_) => {
                let call = client::call(bridge::AGENT_CONTEXT_SERVICE_GET, [(); 0], cx);
                cx.spawn(async move |_, cx| {
                    call.wait().await.map(|v| {
                        let source = Source {
                            value: v.text.clone(),
                            hash: v.hash.clone(),
                        };
                        cx.update(|cx| put_context(v, cx));
                        source
                    })
                })
            }
            File::Settings { .. } => {
                let call = client::call(bridge::AGENT_SETTINGS_SERVICE_GET, [(); 0], cx);
                cx.spawn(async move |_, cx| {
                    call.wait().await.map(|v| {
                        let source = Source {
                            value: v.text.clone(),
                            hash: v.hash.clone(),
                        };
                        cx.update(|cx| put_settings(v, cx));
                        source
                    })
                })
            }
        };
        cx.spawn(async move |this, cx| {
            let result = call.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(source) if keep => {
                        this.draft.clear_error();
                        this.draft.overwrite(&source);
                        this.save(cx);
                    }
                    Ok(source) => this.draft.reset_to(Some(&source)),
                    Err(error) => kira_core::log::warn("ade", "agent file reload", Some(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn discard(&mut self, cx: &mut Context<Self>) {
        let source = self.view(cx).map(|v| Source {
            value: v.text,
            hash: v.hash,
        });
        self.draft.reset_to(source.as_ref());
        cx.notify();
    }

    fn save_bar(&self, view: &FileView, cx: &mut Context<Self>) -> AnyElement {
        let over = self.over(view);
        let size = if over {
            let key = match self.file {
                File::Context(_) => space::ADE_CONTEXT_OVER_SIZE_ERROR,
                File::Settings { .. } => space::ADE_SETTINGS_OVER_SIZE_ERROR,
            };
            t(cx, key, &[("max", Arg::Text(view.max_bytes.to_string()))])
        } else {
            t(
                cx,
                space::ADE_AGENT_FILE_SIZE_STATUS,
                &[
                    ("used", Arg::Text(self.draft.draft().len().to_string())),
                    ("max", Arg::Text(view.max_bytes.to_string())),
                ],
            )
        };
        let colour = if over {
            colours::ERROR
        } else {
            colours::FG_SUBTLE
        };
        let prefix = self.prefix();
        let this = cx.entity();
        let discard = action_button(format!("{prefix}-discard"))
            .label(t(cx, common::ACTION_DISCARD_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(!self.draft.dirty())
            .on_press({
                let this = this.clone();
                move |_, cx| this.update(cx, |this, cx| this.discard(cx))
            });
        let save = action_button(format!("{prefix}-save"))
            .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::Kira)
            .disabled(!self.can_save(cx))
            .pending(self.draft.saving())
            .on_press(move |_, cx| this.update(cx, |this, cx| this.save(cx)));
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(colour.hsla())
                    .child(mark(format!("{prefix}-size"), div().child(text(size)))),
            )
            .child(discard)
            .child(save);
        mark(format!("{prefix}-savebar"), row).into_any_element()
    }

    fn prefix(&self) -> &'static str {
        match self.file {
            File::Context(_) => "ade-context",
            File::Settings { .. } => "ade-settings",
        }
    }

    /// The notes above the editor.
    fn notes(&self, view: &FileView, cx: &App) -> Vec<AnyElement> {
        let prefix = self.prefix();
        let (none, last_good, applies) = match self.file {
            File::Context(_) => (
                space::ADE_CONTEXT_NONE_HINT,
                space::ADE_CONTEXT_LAST_GOOD_HINT,
                space::ADE_CONTEXT_APPLIES_HINT,
            ),
            File::Settings { .. } => (
                space::ADE_SETTINGS_NONE_HINT,
                space::ADE_SETTINGS_LAST_GOOD_HINT,
                space::ADE_SETTINGS_APPLIES_HINT,
            ),
        };
        let note = |id: &str, body: String| {
            mark(format!("{prefix}-{id}"), subtle(body)).into_any_element()
        };
        let mut notes = Vec::new();
        if !view.exists {
            notes.push(note("none", t(cx, none, &[])));
        } else if view.broken {
            let body = text(t(cx, common::CONFIG_FORM_UNREADABLE_STATUS, &[]));
            notes.push(
                mark(
                    "config-file-problem",
                    div().child(alert(AlertVariant::Error).child(body)),
                )
                .into_any_element(),
            );
        }
        if view.last_good {
            notes.push(note("last-good", t(cx, last_good, &[])));
        }
        let mut body = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(subtle(t(cx, applies, &[])));
        if let File::Context(query) = &self.file {
            let labels = query.state(cx).data.map(|v| v.keeps_on_resume.clone());
            for label in labels.unwrap_or_default() {
                let hint = t(
                    cx,
                    space::ADE_CONTEXT_RESUME_HINT,
                    &[("label", Arg::Text(label))],
                );
                body = body.child(mark("ade-context-resume", subtle(hint)));
            }
        }
        notes.push(mark(format!("{prefix}-note"), body).into_any_element());
        if !view.editable {
            notes.push(note(
                "read-only",
                t(cx, common::CONTENT_READ_ONLY_HINT, &[]),
            ));
        }
        notes
    }

    fn result(
        providers: &[agentcfg::ProviderView],
        picked: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = providers
            .iter()
            .find(|p| p.id == picked)
            .or_else(|| providers.first());
        let mut column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_3()
            .child(text(t(cx, common::FIELD_RESULT_LABEL, &[])))
            .child(subtle(t(cx, space::ADE_SETTINGS_RESULT_HINT, &[])));
        if providers.len() > 1 {
            let specs = providers
                .iter()
                .map(|p| TabSpec::new(p.id.clone(), p.label.clone()))
                .collect();
            let this = cx.entity().downgrade();
            let selected = current.map(|p| p.id.clone()).unwrap_or_default();
            let row =
                tabs("ade-settings-providers", specs, selected).on_select(move |id, _, cx| {
                    let id = id.to_string();
                    this.update(cx, |this, cx| {
                        if let File::Settings { provider, .. } = &mut this.file {
                            *provider = id;
                            cx.notify();
                        }
                    })
                    .ok();
                });
            column = column.child(row);
        }
        if let Some(provider) = current {
            column = column.child(mark("ade-settings-provider", received(provider, cx)));
        }
        mark("ade-settings-result", column).into_any_element()
    }
}

fn subtle(body: String) -> Div {
    div()
        .text_color(colours::FG_SUBTLE.hsla())
        .child(text(body))
}

fn lines<'a>(id: &'static str, items: impl Iterator<Item = &'a str>) -> impl IntoElement {
    mark(
        id,
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .children(items.map(|item| div().child(text(item.to_owned())))),
    )
}

/// What one provider receives, as the launch would write it.
fn received(provider: &agentcfg::ProviderView, cx: &App) -> Div {
    let mono = || div().font_family("JetBrains Mono");
    let mut column = div().flex().flex_col().gap_3().min_w_0();
    for file in &provider.files {
        let body = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(mono().child(text(file.name.clone())))
            .child(
                mono()
                    .p_2()
                    .border_1()
                    .border_color(colours::BORDER.hsla())
                    .children(
                        file.text
                            .lines()
                            .map(|line| div().child(text(line.to_owned()))),
                    ),
            );
        column = column.child(mark("ade-settings-file", body));
    }
    if !provider.env.is_empty() {
        let env: Vec<String> = provider
            .env
            .iter()
            .map(|e| format!("{}={}", e.name, e.value))
            .collect();
        column = column
            .child(text(t(cx, common::FIELD_ENVIRONMENT_LABEL, &[])))
            .child(mono().child(lines("ade-settings-env", env.iter().map(String::as_str))));
    }
    if provider.files.is_empty() && provider.env.is_empty() {
        column = column.child(mark(
            "ade-settings-empty",
            subtle(t(cx, space::ADE_SETTINGS_RESULT_EMPTY_HINT, &[])),
        ));
    }
    if !provider.notes.is_empty() {
        column = column.child(lines(
            "ade-settings-notes",
            provider.notes.iter().map(String::as_str),
        ));
    }
    if !provider.kira.is_empty() {
        column = column
            .child(text(t(cx, space::ADE_SETTINGS_RESULT_KIRA_LABEL, &[])))
            .child(lines(
                "ade-settings-kira",
                provider.kira.iter().map(String::as_str),
            ));
    }
    column
}

impl Render for FilePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view(cx);
        if let Some(view) = &view {
            self.draft.follow(Some(&Source {
                value: view.text.clone(),
                hash: view.hash.clone(),
            }));
            if *self.draft.draft() != self.in_editor {
                self.in_editor.clone_from(self.draft.draft());
                let draft = self.in_editor.clone();
                self.editor
                    .update(cx, |editor, cx| editor.set_text(draft, window, cx));
            }
        }
        let save = cx.entity().downgrade();
        self.save_key = Some(Commands::register(
            window,
            ShortcutId::FormSave,
            move |_, cx| {
                save.update(cx, |this, cx| this.save(cx)).ok();
            },
            cx,
        ));
        let prefix = self.prefix();
        let mut left = div().flex().flex_col().flex_1().min_w_0().gap_3();
        let mut aside = None;
        if let Some(view) = &view {
            left = left.children(self.notes(view, cx));
            if view.editable {
                let text = mark(
                    format!("{prefix}-text"),
                    div().h(px(256.0)).child(self.editor.clone()),
                )
                .data("language", self.language);
                left = left.child(text).child(self.save_bar(view, cx));
            }
            if let Some(error) = self.draft.save_error() {
                let mut alert = save_error(prefix, error.to_owned());
                if self.draft.conflict() {
                    let this = cx.entity();
                    let other = this.clone();
                    alert = alert.conflict(
                        t(cx, common::ACTION_REFRESH_LABEL, &[]),
                        move |_, cx| this.update(cx, |this, cx| this.reload(false, cx)),
                        t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
                        move |_, cx| other.update(cx, |this, cx| this.reload(true, cx)),
                    );
                }
                left = left.child(alert);
            }
        }
        if let File::Settings {
            query,
            secrets,
            provider,
        } = &self.file
        {
            let data = query.state(cx).data.cloned();
            if let Some(data) = data {
                let list = SecretList {
                    rows: data
                        .secrets
                        .iter()
                        .map(|s| SecretRow {
                            name: s.name.clone(),
                            set: s.set,
                            referenced: s.referenced,
                        })
                        .collect(),
                    available: data.storage.available,
                    reason: data.storage.reason.clone().filter(|r| !r.is_empty()),
                };
                secrets.update(cx, |secrets, cx| secrets.show(list, cx));
                left = left.child(secrets.clone());
                let (providers, picked) = (data.providers.clone(), provider.clone());
                aside = Some(Self::result(&providers, &picked, cx));
            }
        }
        let body = div()
            .id(SharedString::from(format!("{prefix}-scroll")))
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .flex()
            .items_start()
            .gap(px(lengths::S_5))
            .child(left)
            .children(aside);
        let context = [KeyScope::View, KeyScope::Form]
            .iter()
            .filter_map(|scope| scope.key_context())
            .collect::<Vec<_>>()
            .join(" ");
        div()
            .key_context(context.as_str())
            .flex_1()
            .min_h_0()
            .child(mark(prefix, body))
    }
}

pub(crate) struct AgentsPage {
    sub: Sub,
    pane: Option<(Sub, Entity<FilePane>)>,
}

impl AgentsPage {
    pub(crate) fn new() -> Self {
        Self {
            sub: Sub::Context,
            pane: None,
        }
    }

    /// Runs `then` at once, or after the user drops the unsaved text.
    pub(crate) fn leave(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dirty = self
            .pane
            .as_ref()
            .is_some_and(|(_, pane)| pane.read(cx).draft.dirty());
        if !dirty {
            then(self, cx);
            return;
        }
        let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
            return;
        };
        let body = match self.sub {
            Sub::Context => space::ADE_CONTEXT_DISCARD_CONFIRM_BODY,
            Sub::Settings => space::ADE_SETTINGS_DISCARD_CONFIRM_BODY,
        };
        let question = Question {
            title: t(cx, space::ADE_WORKFLOW_DISCARD_CONFIRM_TITLE, &[]),
            message: t(cx, body, &[]),
            confirm_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
            tone: Tone::Danger,
            secondary_label: String::new(),
            run: None,
        };
        let page = cx.weak_entity();
        overlays
            .confirm
            .update(cx, |dialog: &mut ConfirmDialog, cx| {
                dialog.ask(
                    question,
                    move |choice, cx| {
                        if choice == Choice::Confirm {
                            page.update(cx, |this, cx| {
                                this.pane = None;
                                then(this, cx);
                                cx.notify();
                            })
                            .ok();
                        }
                    },
                    cx,
                );
            });
    }

    fn open(&mut self, sub: Sub, window: &mut Window, cx: &mut Context<Self>) {
        if sub != self.sub {
            self.leave(
                move |this, cx| {
                    this.sub = sub;
                    cx.notify();
                },
                window,
                cx,
            );
        }
    }
}

impl Render for AgentsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sub = self.sub;
        if self.pane.as_ref().is_none_or(|(shown, _)| *shown != sub) {
            match Read::of(sub) {
                Ok(read) => {
                    let pane = cx.new(|cx| FilePane::new(read, window, cx));
                    self.pane = Some((sub, pane));
                }
                Err(error) => kira_core::log::warn("ade", "agent file read", Some(&error)),
            }
        }
        let tab = |id, label: String, to: Sub, cx: &mut Context<Self>| {
            tab_button(id, label, sub == to, cx, move |this, window, cx| {
                this.open(to, window, cx);
            })
        };
        let header = div()
            .flex()
            .flex_none()
            .gap_1()
            .p_1()
            .child(tab(
                "ade-agents-tab-context",
                t(cx, space::ADE_CONTEXT_TAB_LABEL, &[]),
                Sub::Context,
                cx,
            ))
            .child(tab(
                "ade-agents-tab-settings",
                t(cx, common::MODULE_SETTINGS_LABEL, &[]),
                Sub::Settings,
                cx,
            ));
        let pane = self.pane.as_ref().map(|(_, pane)| pane.clone());
        mark(
            "ade-agents",
            div()
                .flex()
                .flex_col()
                .size_full()
                .min_w_0()
                .min_h_0()
                .child(header)
                .children(pane),
        )
    }
}

//! One run file: its text, saved against the hash it was read at.

use gpui::{
    AnyElement, App, AppContext as _, Context, Empty, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, WeakEntity, Window, div,
};
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::text::t;
use kira_core::view::confirm::ask_discard;
use kira_core::view::layers::{HostLayers, LayerSlot};
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, save_error,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::colours;
use kira_wire::bridge as b;
use kira_wire::scripts::{FileArgs, FileView, SaveFileArgs};

use super::config_name;
use super::data::Automations;
use super::dialogs::Dialogs;

pub(crate) struct FileHost {
    dialogs: Entity<Dialogs>,
    open: Option<(Entity<FileDialog>, Subscription)>,
    slot: LayerSlot,
    layers: HostLayers,
    _watch: Subscription,
}

impl FileHost {
    pub(crate) fn new(window_key: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dialogs = Dialogs::of(window_key, cx);
        let watch = cx.observe_in(&dialogs, window, Self::sync);
        Self {
            dialogs,
            open: None,
            slot: LayerSlot::default(),
            layers: HostLayers::of(window, cx),
            _watch: watch,
        }
    }

    fn sync(&mut self, dialogs: Entity<Dialogs>, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = dialogs.read(cx).file.clone();
        let shown = self.open.as_ref().map(|(v, _)| v.read(cx).file.clone());
        if wanted == shown {
            return;
        }
        self.open = wanted.map(|file| {
            let host = cx.entity().downgrade();
            let view = cx.new(|cx| FileDialog::new(file, host, window, cx));
            let subscription = cx.observe(&view, |_, _, cx| cx.notify());
            (view, subscription)
        });
        self.layers
            .sync(&mut self.slot, self.open.is_some(), window, cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialogs.update(cx, |d, cx| {
            d.file = None;
            cx.notify();
        });
    }
}

impl Render for FileHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((view, _)) = &self.open else {
            return Empty.into_any_element();
        };
        let top = self.layers.is_top(&self.slot, cx);
        view.update(cx, |view, _| view.top = top);
        view.clone().into_any_element()
    }
}

/// Puts an answer in the file read's cache, so that the draft never follows an older text.
fn cache_file(view: &FileView, cx: &App) {
    let args = FileArgs {
        file: view.file.clone(),
    };
    if let Ok(key) = Key::new(b::CUSTOM_SCRIPTS_SERVICE_FILE, &(args,)) {
        client::set(&key, view.clone(), cx);
    }
}

struct FileDialog {
    file: String,
    host: WeakEntity<FileHost>,
    store: Entity<Automations>,
    stored: Option<Query<FileView>>,
    draft: GuardedDraft<String>,
    editor: Entity<Editor>,
    error: Option<String>,
    top: bool,
    _subscriptions: Vec<Subscription>,
}

impl FileDialog {
    fn new(
        file: String,
        host: WeakEntity<FileHost>,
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
        })];
        subscriptions.extend(stored.as_ref().map(|q| q.observe(cx)));
        subscriptions.push(cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.load(window, cx);
        }));
        subscriptions.push(cx.subscribe(&editor, |this, editor, event, cx| {
            if *event == EditorEvent::Changed {
                let text = editor.read(cx).text(cx).to_string();
                this.draft.edit(text);
                cx.notify();
            }
        }));
        // A cached answer sends no notify, so it is read here.
        cx.defer_in(window, |this, window, cx| this.load(window, cx));
        Self {
            file,
            host,
            store,
            stored,
            draft: GuardedDraft::new(String::new()),
            editor,
            error: None,
            top: true,
            _subscriptions: subscriptions,
        }
    }

    fn view<'a>(&'a self, cx: &'a App) -> Option<&'a FileView> {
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
    }

    fn show_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.draft.draft().clone();
        if self.editor.read(cx).text(cx).as_ref() != text {
            self.editor
                .update(cx, |editor, cx| editor.set_text(text, window, cx));
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.draft.can_save() {
            return;
        }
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
                app.update(|cx| cache_file(&saved, cx));
                Ok(saved.hash)
            },
            |_, _| {},
        );
        cx.notify();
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
                        cache_file(&fresh, cx);
                        let source = Source {
                            value: fresh.text,
                            hash: fresh.hash,
                        };
                        if keep {
                            this.draft.overwrite(&source);
                            this.draft.clear_error();
                            this.save(cx);
                        } else {
                            this.draft.reset_to(Some(&source));
                            this.show_draft(window, cx);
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
        self.show_draft(window, cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.host.update(cx, |host, cx| host.close(cx)).ok();
    }

    fn body(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let Some(view) = self.view(cx) else {
            if let Some(failed) = self
                .stored
                .as_ref()
                .and_then(|q| q.state(cx).error)
                .map(error_text)
            {
                out.push(
                    mark(
                        "run-file-error",
                        alert(AlertVariant::Error).child(text(failed)),
                    )
                    .into_any_element(),
                );
            }
            return out;
        };
        if view.last_good {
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
        if view.problem.is_some() {
            out.push(
                mark(
                    "config-file-problem",
                    alert(AlertVariant::Error).child(text(t(
                        cx,
                        common::CONFIG_FORM_UNREADABLE_STATUS,
                        &[],
                    ))),
                )
                .into_any_element(),
            );
        }
        if view.editable {
            out.push(
                mark(
                    "run-file-text",
                    div().size_full().child(self.editor.clone()),
                )
                .into_any_element(),
            );
        } else {
            out.push(
                mark(
                    "run-file-read-only",
                    div().child(text(t(cx, common::CONTENT_READ_ONLY_HINT, &[]))),
                )
                .into_any_element(),
            );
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

impl Render for FileDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let script = self
            .view(cx)
            .and_then(|v| self.store.read(cx).script(&v.id, cx))
            .map(|s| s.name.clone());
        let title = script.unwrap_or_else(|| config_name(&self.file).to_owned());
        let body = self.body(cx);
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
        for child in body {
            surface = surface.body(child);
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
                    .disabled(!self.draft.can_save())
                    .pending(self.draft.saving())
                    .on_press(move |_, cx| {
                        save.update(cx, |this, cx| this.save(cx)).ok();
                    }),
            )
    }
}

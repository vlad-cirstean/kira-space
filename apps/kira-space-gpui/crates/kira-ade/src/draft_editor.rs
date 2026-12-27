//! A markdown or YAML file edited against the hash it was read at, the editor kept in step with the
//! draft.

use gpui::{
    App, Context, Div, Entity, InteractiveElement as _, Subscription, Task, Window, WindowId, div,
};
use kira_core::behaviour::draft::{GuardedDraft, Source};
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::confirm::Question;
use kira_core::shortcuts::{Scope, ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::confirm::ask;
use kira_core::view::save_failure::save_failure;
use kira_editor::{Editor, EditorEvent, EditorOptions};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::CallError;
use kira_ui::controls::SaveError;
use kira_ui::forms::{SaveBar, save_bar};

/// The view that owns a [`DraftEditor`].
pub(crate) trait DraftPane: Sized + 'static {
    fn doc(&mut self) -> &mut DraftEditor;
    fn save(&mut self, cx: &mut Context<Self>);
    /// Puts the draft back to the read file.
    fn discard(&mut self, cx: &mut Context<Self>);
    /// What the log calls a read of the file that failed.
    const RELOAD: &'static str;
    /// Reads the file again, caching the answer.
    fn reread(&mut self, cx: &mut Context<Self>) -> Task<Result<Source<String>, CallError>>;

    /// Reads the file again: `keep` writes the typed draft over it, else the fresh text replaces
    /// it.
    fn reload(&mut self, keep: bool, cx: &mut Context<Self>) {
        let read = self.reread(cx);
        cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(source) if keep => {
                        this.doc().draft.clear_error();
                        this.doc().draft.overwrite(&source);
                        this.save(cx);
                    }
                    Ok(source) => this.doc().draft.reset_to(Some(&source)),
                    Err(error) => kira_core::log::warn("ade", Self::RELOAD, Some(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// A page showing one [`DraftPane`] at a time, which asks before leaving unsaved text.
pub(crate) trait DraftPage: Sized + 'static {
    fn dirty(&self, cx: &App) -> bool;
    /// What the question says would be lost.
    fn discard_body(&self) -> Message;
    fn drop_pane(&mut self);

    /// Runs `then` at once, or once the user discards the unsaved text.
    fn leave(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window_id: WindowId,
        cx: &mut Context<Self>,
    ) {
        if !self.dirty(cx) {
            then(self, cx);
            return;
        }
        let page = cx.weak_entity();
        let title = t(cx, space::ADE_WORKFLOW_DISCARD_CONFIRM_TITLE, &[]);
        let body = t(cx, self.discard_body(), &[]);
        let question = Question::discard(title, body, cx);
        ask(question, window_id, cx, move |cx| {
            page.update(cx, |this, cx| {
                this.drop_pane();
                then(this, cx);
                cx.notify();
            })
            .ok();
        });
    }
}

pub(crate) struct DraftEditor {
    pub(crate) draft: GuardedDraft<String>,
    pub(crate) editor: Entity<Editor>,
    /// The text the editor holds, so that only a draft that moved is written into it.
    in_editor: String,
    /// The save chord and the submit one, which the web's panes answer alike.
    save_keys: Option<[Registration; 2]>,
    _edited: Subscription,
}

impl DraftEditor {
    pub(crate) fn new<V: DraftPane>(
        options: EditorOptions,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let editor = Editor::new(options, String::new(), window, cx);
        let _edited = cx.subscribe(&editor, |this: &mut V, editor, event: &EditorEvent, cx| {
            if *event == EditorEvent::Changed {
                let text = editor.read(cx).text(cx).to_string();
                let doc = this.doc();
                if text != doc.in_editor {
                    doc.in_editor.clone_from(&text);
                    doc.draft.edit(text);
                    cx.notify();
                }
            }
        });
        Self {
            draft: GuardedDraft::new(String::new()),
            editor,
            in_editor: String::new(),
            save_keys: None,
            _edited,
        }
    }

    /// Takes the read file, and binds the save shortcut to `V`; called on each draw.
    pub(crate) fn follow<V: DraftPane>(
        &mut self,
        source: Option<&Source<String>>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        if source.is_some() {
            self.draft.follow(source);
            if *self.draft.draft() != self.in_editor {
                self.in_editor.clone_from(self.draft.draft());
                let draft = self.in_editor.clone();
                self.editor
                    .update(cx, |editor, cx| editor.set_text(draft, window, cx));
            }
        }
        self.save_keys = Some([ShortcutId::FormSave, ShortcutId::FormSubmit].map(|id| {
            let save = cx.entity().downgrade();
            Commands::register(
                window,
                id,
                move |_, cx| {
                    save.update(cx, |this, cx| this.save(cx)).ok();
                },
                cx,
            )
        }));
    }

    /// The draft's save bar; the caller adds what it shows at the left.
    pub(crate) fn bar<V: DraftPane>(&self, prefix: &'static str, cx: &mut Context<V>) -> SaveBar {
        let this = cx.entity();
        let other = this.clone();
        save_bar(
            prefix,
            t(cx, common::ACTION_DISCARD_LABEL, &[]),
            t(cx, common::ACTION_SAVE_LABEL, &[]),
        )
        .dirty(self.draft.dirty())
        .saving(self.draft.saving())
        .shortcut(chord(ShortcutId::FormSave, cx))
        .on_save(move |_, cx| this.update(cx, |this, cx| this.save(cx)))
        .on_discard(move |_, cx| other.update(cx, |this, cx| this.discard(cx)))
    }

    /// The refused save, offering Refresh and Overwrite when the file moved on.
    pub(crate) fn failure<V: DraftPane>(
        &self,
        prefix: &'static str,
        cx: &mut Context<V>,
    ) -> Option<SaveError> {
        save_failure(
            prefix,
            self.draft.save_error().map(str::to_owned),
            self.draft.conflict(),
            |this: &mut V, keep, _, cx| this.reload(keep, cx),
            cx,
        )
    }
}

/// The wrapper that makes the save shortcut a form's.
pub(crate) fn form_scope() -> Div {
    let context = [Scope::View, Scope::Form]
        .iter()
        .filter_map(|scope| scope.key_context())
        .collect::<Vec<_>>()
        .join(" ");
    div().key_context(context.as_str())
}

//! The read-only and editable view of one text file: repository, local and task files differ only
//! in their [`FileIo`], their edit mode and their testid prefix.

use gpui_component::h_flex;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AppContext as _, Bounds, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Point, Render, SharedString, Styled as _,
    Subscription, Window, div,
};
use kira_core::behaviour::action::is_conflict;
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::behaviour::answer::answered_in;
use kira_core::clock::Clock;
use kira_core::commands::{Commands, Registration};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::settings::SettingsStore;
use kira_core::shortcuts::{Scope as KeyScope, ShortcutId, chord};
use kira_core::stores::Shared;
use kira_core::tabs::buffers::{FileBuffers, FileDropped};
use kira_core::tabs::repo::Reveal as Caret;
use kira_core::text::{t, toggle_items};
use kira_core::view::confirm::ask_discard;
use kira_core::view::overlays;
use kira_core::work::blame::BlameLine;
use kira_core::work::file_edit::{EditConflict, FileEdit};
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::Translator;
use kira_i18n::messages::catalog::{common, space};
use kira_markdown::{Fit, Flavour, Markdown};
use kira_query::client::CallError;
use kira_query::error::error_text;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, badge, bounds_probe,
    empty_state, error_alert, is_menu_key, save_error,
};
use kira_ui::forms::{ToggleVariant, single_pick};
use kira_ui::layout::{Ground, pane_root};
use kira_ui::mark::{mark, text};
use kira_ui::panel::toolbar;
use kira_ui::style::sr_only;
use kira_wire::codeworkspace::{EditContent, FileContent, FileStat};

use crate::blame::{BlameSource, LineBlame, annotation, byline, hint};
use crate::file_io::FileIo;
use crate::language::language;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    ReadOnly,
    /// Read only until the Edit button.
    Toggle,
    /// Writable from the first read.
    Always,
}

#[derive(Clone, Debug)]
pub struct FileSpec {
    pub tab_id: String,
    pub path: String,
    /// `repo-file` yields `repo-file-editor`, `repo-file-edit` and so on.
    pub prefix: &'static str,
    pub mode: Mode,
    pub reading: bool,
    /// Where the caret goes once the text arrives.
    pub at: Option<Caret>,
}

#[derive(Clone, Copy, Debug)]
pub enum FileViewEvent {
    /// An edit began: a preview tab holding the draft must stay.
    Promote,
    Reading(bool),
    /// The caret moved to this line, from 1.
    Cursor(u32),
    /// The editor was built, anew after a mode change.
    Editor,
}

enum Phase {
    Loading,
    Shown,
    Binary,
    TooLarge,
    Missing,
    Failed(SharedString),
}

/// Shows a commit, by id, in its repository's graph.
pub type Reveal = Rc<dyn Fn(&str, &mut gpui::App)>;

pub struct FileView {
    spec: FileSpec,
    io: Rc<dyn FileIo>,
    phase: Phase,
    editor: Option<Entity<Editor>>,
    editor_events: Option<Subscription>,
    markdown: Option<Entity<Markdown>>,
    /// The text the buffer was last synced with: the disk's.
    saved: SharedString,
    /// Of the text read last, for a reread that skips an unchanged file.
    stat: Option<FileStat>,
    edit: Entity<FileEdit>,
    seen_discard: u64,
    reading: bool,
    read_only: bool,
    not_utf8: bool,
    saving: AsyncAction,
    /// The read for editing, and the look at the disk after a write conflicts.
    fetching: AsyncAction,
    error: Option<SharedString>,
    pending: Option<Caret>,
    line: u32,
    /// What blames the saved text; dropped while the buffer differs from it.
    blame_source: Option<Rc<dyn BlameSource>>,
    blame: Option<(Entity<LineBlame>, Subscription)>,
    annotation: Option<SharedString>,
    reveal_commit: Option<Reveal>,
    translator: Translator,
    save_key: Option<Registration>,
    /// Where the editor was drawn: the menu key's fallback while the caret is out of view.
    editor_at: Rc<Cell<Bounds<Pixels>>>,
    find_key: Option<Registration>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<FileViewEvent> for FileView {}

/// The edit sessions of the window's files.
pub fn file_edit(cx: &mut gpui::App) -> Entity<FileEdit> {
    Shared::get_or_new(cx, |cx| {
        // A closed tab takes its session with it.
        let buffers = FileBuffers::shared(cx);
        cx.subscribe(
            &buffers,
            |edit: &mut FileEdit, _, dropped: &FileDropped, _| {
                edit.end(&dropped.0);
            },
        )
        .detach();
        FileEdit::default()
    })
}

/// The byte offset `units` UTF-16 code units into `s`, where the backend counts.
pub fn byte_at(s: &str, units: i64) -> usize {
    let mut left = usize::try_from(units).unwrap_or(0);
    for (at, ch) in s.char_indices() {
        if left < ch.len_utf16() {
            return at;
        }
        left -= ch.len_utf16();
    }
    s.len()
}

/// What `at` covers in `text`: its columns, or the start of its line.
fn selected(text: &str, at: Caret) -> Range<usize> {
    let start = line_start(text, at.line);
    let line = text[start..].split('\n').next().unwrap_or_default();
    let offset = |column: i64| start + byte_at(line, column - 1);
    let from = at.column.map_or(start, offset);
    from..at.end_column.map_or(from, offset).max(from)
}

fn select(editor: &Entity<Editor>, at: Caret, cx: &mut gpui::App) {
    editor.update(cx, |editor, cx| {
        let range = selected(&editor.text(cx), at);
        editor.set_selection(range, cx);
    });
}

/// The byte offset where line `line`, counted from 1, starts.
fn line_start(text: &str, line: i64) -> usize {
    let skip = usize::try_from(line.saturating_sub(1)).unwrap_or(0);
    text.split_inclusive('\n').take(skip).map(str::len).sum()
}

impl FileView {
    pub fn new(
        spec: FileSpec,
        io: Rc<dyn FileIo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let edit = file_edit(cx);
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.editing(cx) {
                this.check_disk(window, cx);
            }
        });
        let discard = cx.observe_in(&edit, window, Self::follow_discard);
        let settings = SettingsStore::on_change(cx, |this: &mut Self, cx| {
            this.sync_blame(cx);
            cx.notify();
        });
        let mut view = Self {
            reading: spec.reading,
            pending: spec.at,
            seen_discard: edit.read(cx).discard_gen,
            spec,
            io,
            phase: Phase::Loading,
            editor: None,
            editor_events: None,
            markdown: None,
            saved: SharedString::default(),
            stat: None,
            edit,
            read_only: false,
            not_utf8: false,
            saving: AsyncAction::default(),
            fetching: AsyncAction::default(),
            error: None,
            line: 1,
            blame_source: None,
            blame: None,
            annotation: None,
            reveal_commit: None,
            translator: Translator::new(Clock::locale(cx).clone()),
            save_key: None,
            editor_at: Rc::default(),
            find_key: None,
            _subscriptions: [activation, discard, settings],
        };
        view.load(window, cx);
        view
    }

    /// Blames the caret's line with `source`, for the file as last saved.
    /// `reveal` shows a commit in its graph, where the window has one.
    pub fn set_blame_source(
        &mut self,
        source: Rc<dyn BlameSource>,
        reveal: Option<Reveal>,
        cx: &mut Context<Self>,
    ) {
        self.blame_source = Some(source);
        self.reveal_commit = reveal;
        self.sync_blame(cx);
    }

    /// Blame runs for a clean, read buffer while the setting is on.
    fn sync_blame(&mut self, cx: &mut Context<Self>) {
        // A file that is always writable blames while it is clean.
        let still = if self.spec.mode == Mode::Always {
            !self.dirty(cx)
        } else {
            !self.editing(cx)
        };
        // The status bar shows it too, so the setting only hides the annotation.
        let wanted = matches!(self.phase, Phase::Shown) && still;
        match (&self.blame_source, wanted) {
            (Some(source), true) if self.blame.is_none() => {
                let (source, line) = (source.clone(), self.line);
                let blame = cx.new(|cx| LineBlame::new(source, line, cx));
                let shown = cx.observe(&blame, |this, _, cx| this.paint_blame(cx));
                self.blame = Some((blame, shown));
            }
            (_, false) => self.blame = None,
            _ => {}
        }
        self.paint_blame(cx);
    }

    fn paint_blame(&mut self, cx: &mut Context<Self>) {
        let inline = SettingsStore::get(cx).appearance.inline_blame;
        self.annotation = self
            .blame
            .as_ref()
            .filter(|_| inline)
            .and_then(|(blame, _)| annotation(&self.translator, blame.read(cx).shown(), cx))
            .map(Into::into);
        if let Some(editor) = &self.editor {
            let text = self.annotation.clone();
            let hint = self
                .blame
                .as_ref()
                .and_then(|(blame, _)| hint(blame.read(cx).shown(), cx))
                .map(Into::into);
            editor.update(cx, |editor, cx| {
                editor.set_blame(text, cx);
                editor.set_blame_hint(hint, cx);
            });
        }
        cx.notify();
    }

    fn blame_menu(&self, at: Point<Pixels>, window: &Window, cx: &mut gpui::App) {
        let Some((blame, _)) = &self.blame else {
            return;
        };
        let (BlameLine::Resolved { sha, .. }, Some(reveal)) =
            (blame.read(cx).shown(), &self.reveal_commit)
        else {
            return;
        };
        let (sha, reveal) = (sha.clone(), reveal.clone());
        let entry = Entry {
            id: "blame-reveal".into(),
            label: t(cx, space::REPO_BLAME_OPEN_IN_GRAPH_LABEL, &[]).into(),
            ..Entry::default()
        };
        let items = vec![MenuItem::item(entry, move |cx| reveal(&sha, cx))];
        overlays::open_menu(window, at, items, cx);
    }

    /// The blame of the caret line, none while the buffer differs from what was blamed.
    pub fn blame_line(&self, cx: &gpui::App) -> BlameLine {
        self.blame
            .as_ref()
            .map(|(blame, _)| blame.read(cx).shown().clone())
            .unwrap_or_default()
    }

    /// The caret line's blame as a status bar shows it.
    pub fn blame_byline(&self, cx: &gpui::App) -> Option<String> {
        let (blame, _) = self.blame.as_ref()?;
        byline(&self.translator, blame.read(cx).shown(), cx)
    }

    pub fn editor(&self) -> Option<&Entity<Editor>> {
        self.editor.as_ref()
    }

    pub fn editing(&self, cx: &gpui::App) -> bool {
        self.edit.read(cx).is_editing(&self.spec.tab_id)
    }

    fn dirty(&self, cx: &gpui::App) -> bool {
        self.edit.read(cx).is_dirty(&self.spec.tab_id)
    }

    /// Puts the caret on `at`, selecting its columns, now or when the text arrives.
    pub fn reveal(&mut self, at: Caret, window: &mut Window, cx: &mut Context<Self>) {
        match &self.editor {
            Some(editor) => {
                select(editor, at, cx);
                editor.update(cx, |editor, cx| editor.focus(window, cx));
            }
            None => self.pending = Some(at),
        }
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.io.read(cx);
        answered_in(read, window, cx, Self::loaded).detach();
    }

    fn loaded(
        &mut self,
        answer: Result<FileContent, CallError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let content = match answer {
            Ok(content) => content,
            Err(error) => {
                self.phase = Phase::Failed(error_text(&error).into());
                cx.notify();
                return;
            }
        };
        self.phase = match content.kind.as_str() {
            "binary" => Phase::Binary,
            "tooLarge" => Phase::TooLarge,
            "missing" => Phase::Missing,
            _ => Phase::Shown,
        };
        if !matches!(self.phase, Phase::Shown) {
            cx.notify();
            return;
        }
        self.read_only = content.read_only;
        self.not_utf8 = content.not_utf8;
        self.saved = content.text.clone().into();
        self.stat.clone_from(&content.stat);
        let writable = self.spec.mode == Mode::Always && !content.read_only && !content.not_utf8;
        self.build_editor(self.saved.clone(), !writable, window, cx);
        if writable {
            let hash = content.stat.map(|stat| stat.hash).unwrap_or_default();
            let id = self.spec.tab_id.clone();
            self.edit.update(cx, |edit, cx| {
                edit.begin(&id, hash, 0);
                cx.notify();
            });
        }
        // No focus: a restored tab has a caret line too, and must not take the keyboard.
        if let (Some(at), Some(editor)) = (self.pending.take(), &self.editor) {
            select(editor, at, cx);
        }
        self.sync_blame(cx);
        self.show_markdown(window, cx);
        cx.notify();
    }

    /// The file is on screen again: what was read may be stale. A draft is left alone.
    pub fn reread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fetching.pending() || self.editing(cx) || matches!(self.phase, Phase::Loading) {
            return;
        }
        let read = self.io.read_since(self.stat.clone(), cx);
        answered_in(read, window, cx, |this, answer, window, cx| {
            if this.editing(cx) {
                return;
            }
            match answer {
                Ok(content) if content.kind == "unchanged" => {}
                Ok(content) if content.kind == "found" && this.editor.is_some() => {
                    this.phase = Phase::Shown;
                    this.read_only = content.read_only;
                    this.not_utf8 = content.not_utf8;
                    this.stat = content.stat;
                    this.saved = content.text.into();
                    if let Some(editor) = &this.editor {
                        let text = this.saved.clone();
                        editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
                    }
                    this.show_markdown(window, cx);
                    cx.notify();
                }
                answer => this.loaded(answer, window, cx),
            }
        })
        .detach();
    }

    /// The editor is kept, so the caret and the scroll stay.
    fn set_writable(&mut self, writable: bool, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            editor.update(cx, |editor, cx| editor.set_readonly(!writable, cx));
        }
    }

    fn build_editor(
        &mut self,
        text: SharedString,
        readonly: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = EditorOptions {
            language: language(&self.spec.path),
            label: self.spec.path.clone().into(),
            readonly,
            flush: true,
            wrap: kira_editor::Wrap::Off,
            fixed_font: false,
            auto_close: false,
        };
        let editor = Editor::new(options, text, window, cx);
        editor.update(cx, |editor, cx| editor.set_file_viewer(window, cx));
        self.editor_events = Some(cx.subscribe(&editor, Self::on_editor));
        self.editor = Some(editor);
        // A new editor shows no annotation until painted.
        self.paint_blame(cx);
        cx.emit(FileViewEvent::Editor);
    }

    fn on_editor(&mut self, editor: Entity<Editor>, event: &EditorEvent, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Changed => {
                let dirty = *editor.read(cx).document() != self.saved;
                if dirty && !self.dirty(cx) {
                    cx.emit(FileViewEvent::Promote);
                }
                self.set_dirty(dirty, cx);
            }
            EditorEvent::Cursor(offset) => {
                let line = editor.read(cx).line_of(*offset, cx) + 1;
                self.line = u32::try_from(line).unwrap_or(u32::MAX);
                if let Some((blame, _)) = &self.blame {
                    let line = self.line;
                    blame.update(cx, |blame, cx| blame.at(line, cx));
                }
                cx.emit(FileViewEvent::Cursor(self.line));
            }
            EditorEvent::Focus | EditorEvent::Blur => {}
        }
    }

    fn set_dirty(&mut self, dirty: bool, cx: &mut Context<Self>) {
        let id = self.spec.tab_id.clone();
        self.edit.update(cx, |edit, cx| {
            edit.set_dirty(&id, dirty);
            cx.notify();
        });
        FileBuffers::shared(cx).update(cx, |buffers, cx| buffers.set_dirty(&id, dirty, cx));
        if dirty {
            self.blame = None;
            self.paint_blame(cx);
        } else if self.spec.mode == Mode::Always {
            self.sync_blame(cx);
        }
        cx.notify();
    }

    fn set_conflict(&mut self, conflict: Option<EditConflict>, cx: &mut Context<Self>) {
        let id = self.spec.tab_id.clone();
        self.edit.update(cx, |edit, cx| {
            edit.set_conflict(&id, conflict);
            cx.notify();
        });
        cx.notify();
    }

    /// Replaces the buffer with `text` as the new clean, saved state.
    fn sync(&mut self, text: String, hash: String, window: &mut Window, cx: &mut Context<Self>) {
        self.saved = text.into();
        if let Some(editor) = &self.editor {
            let text = self.saved.clone();
            editor.update(cx, |editor, cx| editor.set_text(text, window, cx));
        }
        let id = self.spec.tab_id.clone();
        self.edit.update(cx, |edit, cx| {
            edit.mark_saved(&id, hash, 0);
            cx.notify();
        });
        self.set_dirty(false, cx);
        self.show_markdown(window, cx);
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message.into());
        cx.notify();
    }

    fn refusal(&self, content: &EditContent, cx: &gpui::App) -> String {
        let message = match content.kind.as_str() {
            "readOnly" => common::STATE_READ_ONLY_STATUS,
            "notUtf8" => space::REPO_FILE_NOT_UTF8_ERROR,
            "binary" => space::REPO_VIEW_BINARY_PREVIEW_EMPTY,
            "tooLarge" => space::REPO_VIEW_TOO_LARGE_PREVIEW_EMPTY,
            _ => space::REPO_VIEW_MISSING_EMPTY,
        };
        t(cx, message, &[])
    }

    /// Reads the file for editing and hands the answer to `then`.
    fn read_fresh(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, EditContent, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let read = self.io.read_for_edit(cx);
        self.fetching.run_in(
            window,
            cx,
            |this: &mut Self| &mut this.fetching,
            |_| async move { Ok(read.await) },
            |answer, this, window, cx| match answer {
                Ok(content) => then(this, content, window, cx),
                Err(error) => this.fail(error_text(&error), cx),
            },
        );
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        if self.fetching.pending() || self.editing(cx) {
            return;
        }
        self.read_fresh(window, cx, |this, fresh, window, cx| {
            if fresh.kind != "found" {
                let message = this.refusal(&fresh, cx);
                this.fail(message, cx);
                return;
            }
            if this.reading {
                this.set_reading(false, window, cx);
            }
            cx.emit(FileViewEvent::Promote);
            let id = this.spec.tab_id.clone();
            this.edit.update(cx, |edit, cx| {
                edit.begin(&id, fresh.hash.clone(), 0);
                cx.notify();
            });
            // The draft starts from the disk's text, which may be newer than the one shown.
            this.sync(fresh.text, fresh.hash, window, cx);
            this.sync_blame(cx);
            this.set_writable(true, cx);
            if let Some(editor) = &this.editor {
                editor.update(cx, |editor, cx| editor.focus(window, cx));
            }
        });
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.spec.tab_id.clone();
        self.set_dirty(false, cx);
        self.edit.update(cx, |edit, cx| {
            edit.end(&id);
            cx.notify();
        });
        if self.spec.mode == Mode::Toggle {
            self.set_writable(false, cx);
        }
        self.sync_blame(cx);
        self.show_markdown(window, cx);
    }

    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editing(cx) {
            return;
        }
        if !self.dirty(cx) {
            self.leave(window, cx);
            return;
        }
        let view = cx.weak_entity();
        let handle = window.window_handle();
        ask_discard(window, cx, move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |this, cx| this.discard(window, cx)).ok();
                })
                .ok();
        });
    }

    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_disk(window, cx, |this, fresh, window, cx| {
            this.sync(fresh.text, fresh.hash, window, cx);
            this.leave(window, cx);
        });
    }

    fn gone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        self.editor = None;
        self.editor_events = None;
        self.phase = Phase::Missing;
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist(false, window, cx);
    }

    fn persist(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let session = self.edit.read(cx).session(&self.spec.tab_id);
        let Some((base, dirty)) = session.map(|s| (s.base_hash.clone(), s.dirty)) else {
            return;
        };
        if self.saving.pending() || (!force && !dirty) {
            return;
        }
        let written = editor.read(cx).text(cx);
        self.error = None;
        let write = self.io.write(written.to_string(), base, cx);
        self.saving.run_in(
            window,
            cx,
            |this: &mut Self| &mut this.saving,
            |cx| held(cx, async move { Ok(write.await) }, |_, _| {}),
            |answer, this, window, cx| match answer {
                Ok(hash) => this.wrote(written, hash, window, cx),
                Err(error) if is_conflict(&error) => {
                    this.read_fresh(window, cx, |this, fresh, _, cx| {
                        let conflict = if fresh.kind == "missing" {
                            EditConflict::Gone
                        } else {
                            EditConflict::Changed
                        };
                        this.set_conflict(Some(conflict), cx);
                    })
                }
                Err(error) => this.fail(error_text(&error), cx),
            },
        );
    }

    fn wrote(
        &mut self,
        written: SharedString,
        hash: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saved = written;
        let id = self.spec.tab_id.clone();
        self.edit.update(cx, |edit, cx| {
            edit.mark_saved(&id, hash, 0);
            cx.notify();
        });
        // The user may have typed while the write ran.
        let typed = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.read(cx).text(cx) != self.saved);
        self.set_dirty(typed, cx);
        self.show_markdown(window, cx);
    }

    /// Takes the file's current hash as the new base, then saves over it.
    fn overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_fresh(window, cx, |this, fresh, window, cx| {
            if fresh.kind != "found" && fresh.kind != "missing" {
                let message = this.refusal(&fresh, cx);
                this.fail(message, cx);
                return;
            }
            let id = this.spec.tab_id.clone();
            this.edit.update(cx, |edit, cx| {
                edit.mark_saved(&id, fresh.hash, 0);
                cx.notify();
            });
            this.persist(true, window, cx);
        });
    }

    /// Discards the buffer for the file on disk, staying in edit mode.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_disk(window, cx, |this, fresh, window, cx| {
            this.error = None;
            this.sync(fresh.text, fresh.hash, window, cx);
        });
    }

    /// A fresh read for `found`; a gone file leaves the editor, any other refusal shows.
    fn read_disk(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        found: impl FnOnce(&mut Self, EditContent, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.read_fresh(window, cx, |this, fresh, window, cx| {
            match fresh.kind.as_str() {
                "found" => found(this, fresh, window, cx),
                "missing" => this.gone(window, cx),
                _ => {
                    let message = this.refusal(&fresh, cx);
                    this.fail(message, cx);
                }
            }
        });
    }

    /// The file may have changed under the editor: a clean buffer follows the disk, a dirty one
    /// raises the conflict now, not at Save.
    fn check_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fetching.pending() {
            return;
        }
        self.read_fresh(window, cx, |this, fresh, window, cx| {
            let session = this.edit.read(cx).session(&this.spec.tab_id);
            let Some((base, dirty)) = session.map(|s| (s.base_hash.clone(), s.dirty)) else {
                return;
            };
            match fresh.kind.as_str() {
                "missing" if this.spec.mode == Mode::Always && !dirty => this.gone(window, cx),
                "missing" => this.set_conflict(Some(EditConflict::Gone), cx),
                "found" if fresh.hash == base => {}
                "found" if !dirty => this.sync(fresh.text, fresh.hash, window, cx),
                _ => this.set_conflict(Some(EditConflict::Changed), cx),
            }
        });
    }

    /// A window close that discards may only hide the window, which keeps its drafts: drop them
    /// now.
    fn follow_discard(
        &mut self,
        edit: Entity<FileEdit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = edit.read(cx).discard_gen;
        if generation != self.seen_discard {
            self.seen_discard = generation;
            if edit.read(cx).discarded.contains(&self.spec.tab_id) {
                self.restore(window, cx);
            }
        }
        cx.notify();
    }

    /// The draft's session has ended: the buffer takes the disk text, and a file that is always
    /// writable starts a new session.
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_disk(window, cx, |this, fresh, window, cx| {
            this.sync(fresh.text, fresh.hash.clone(), window, cx);
            if this.spec.mode == Mode::Always {
                let id = this.spec.tab_id.clone();
                this.edit.update(cx, |edit, cx| {
                    edit.begin(&id, fresh.hash, 0);
                    cx.notify();
                });
            } else {
                this.leave(window, cx);
            }
        });
    }

    fn is_markdown(&self) -> bool {
        language(&self.spec.path) == EditorLanguage::Markdown
    }

    fn set_reading(&mut self, reading: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading == reading {
            return;
        }
        self.reading = reading;
        self.show_markdown(window, cx);
        cx.emit(FileViewEvent::Reading(reading));
        cx.notify();
    }

    fn show_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.reading || !self.is_markdown() {
            return;
        }
        let (prefix, path) = (self.spec.prefix, self.spec.path.clone());
        let markdown = self
            .markdown
            .get_or_insert_with(|| {
                cx.new(|_| Markdown::new(prefix, path, Flavour::Reading, Fit::Pane))
            })
            .clone();
        let text = self.saved.clone();
        markdown.update(cx, |markdown, cx| markdown.set_text(text, window, cx));
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let editing = self.editing(cx);
        let prefix = self.spec.prefix;
        let can_edit = self.spec.mode == Mode::Toggle;
        let markdown = self.is_markdown() && !(can_edit && editing);
        if !markdown && !can_edit {
            return None;
        }
        let mut bar = toolbar();
        if markdown {
            let view = cx.entity();
            let items = toggle_items(
                &[
                    ("source", common::FIELD_SOURCE_LABEL),
                    ("reading", space::REPO_VIEW_READING_LABEL),
                ],
                cx,
            );
            let shown = if self.reading { "reading" } else { "source" };
            let id = format!("{prefix}-view");
            let toggle = single_pick(id, items, shown, move |value, window, cx| {
                let reading = value == "reading";
                view.update(cx, |this, cx| this.set_reading(reading, window, cx));
            })
            .variant(ToggleVariant::Outline);
            bar = bar.child(mark(format!("{prefix}-view-toggle"), div().child(toggle)));
        }
        if can_edit {
            bar = bar
                .child(div().flex_1())
                .children(self.edit_buttons(editing, cx));
        }
        Some(bar)
    }

    fn edit_buttons(&self, editing: bool, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let prefix = self.spec.prefix;
        let press = |cx: &Context<Self>, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = cx.entity();
            move |window: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |this, cx| run(this, window, cx));
            }
        };
        let button = |name: &str| {
            action_button(format!("{prefix}-{name}"))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
        };
        if !editing {
            let edit = button("edit")
                .icon("edit")
                .label(t(cx, common::ACTION_EDIT_LABEL, &[]))
                .disabled(self.fetching.pending())
                .on_press(press(cx, Self::enter));
            return vec![edit.into_any_element()];
        }
        let dirty = self.dirty(cx);
        let mut buttons = Vec::new();
        if dirty {
            let modified = badge(format!("{prefix}-modified")).label(t(
                cx,
                common::STATE_UNSAVED_CHANGES_STATUS,
                &[],
            ));
            buttons.push(modified.into_any_element());
        }
        let save = button("save")
            .icon("save")
            .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
            .shortcut(chord(ShortcutId::FormSave, cx))
            .disabled(!dirty)
            .pending(self.saving.pending())
            .on_press(press(cx, Self::save));
        buttons.push(save.into_any_element());
        let done = button("done")
            .icon("check")
            .label(t(cx, common::DONE_STATUS, &[]))
            .disabled(self.saving.pending() || self.fetching.pending())
            .on_press(press(cx, Self::done));
        buttons.push(done.into_any_element());
        buttons
    }

    fn strips(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let prefix = self.spec.prefix;
        let mut strips = Vec::new();
        let conflict = self
            .edit
            .read(cx)
            .session(&self.spec.tab_id)
            .and_then(|s| s.conflict);
        if let Some(conflict) = conflict {
            let body = match conflict {
                EditConflict::Gone => space::REPO_FILE_DELETED_ON_DISK_BODY,
                EditConflict::Changed => space::REPO_FILE_CHANGED_ON_DISK_BODY,
            };
            let (reload, overwrite) = (cx.entity(), cx.entity());
            let strip = save_error(prefix, t(cx, body, &[]))
                .variant(AlertVariant::Warn)
                .conflict(
                    t(cx, common::ACTION_REFRESH_LABEL, &[]),
                    move |window, cx| reload.update(cx, |this, cx| this.reload(window, cx)),
                    t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
                    move |window, cx| overwrite.update(cx, |this, cx| this.overwrite(window, cx)),
                );
            strips.push(strip.into_any_element());
        }
        let edit_error = error_alert(format!("{prefix}-edit-error"), self.error.clone()).strip();
        strips.extend(edit_error.into_iter().map(IntoElement::into_any_element));
        if self.spec.mode == Mode::Always && self.dirty(cx) && conflict.is_none() {
            let view = cx.entity();
            let save = action_button(format!("{prefix}-save"))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::Kira)
                .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                .shortcut(chord(ShortcutId::FormSave, cx))
                .pending(self.saving.pending())
                .on_press(move |window, cx| view.update(cx, |this, cx| this.save(window, cx)));
            let banner = h_flex()
                .justify_between()
                .child(text(t(cx, common::STATE_UNSAVED_CHANGES_STATUS, &[])))
                .child(save);
            let alert = alert(AlertVariant::Info)
                .strip(true)
                .icon("circle-filled")
                .child(banner);
            strips.push(mark(format!("{prefix}-unsaved"), div().child(alert)).into_any_element());
        }
        for (shown, id, message) in [
            (self.read_only, "read-only", common::STATE_READ_ONLY_STATUS),
            (self.not_utf8, "not-utf8", space::REPO_FILE_NOT_UTF8_ERROR),
        ] {
            if shown && self.spec.mode == Mode::Always {
                let alert = alert(AlertVariant::Info)
                    .strip(true)
                    .child(text(t(cx, message, &[])));
                strips.push(mark(format!("{prefix}-{id}"), div().child(alert)).into_any_element());
            }
        }
        strips
    }

    fn unavailable(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (icon, title, description) = match &self.phase {
            Phase::Binary => ("file-binary", space::REPO_VIEW_BINARY_PREVIEW_EMPTY, None),
            Phase::TooLarge => ("warning", space::REPO_VIEW_TOO_LARGE_PREVIEW_EMPTY, None),
            Phase::Missing => ("warning", space::REPO_VIEW_MISSING_EMPTY, None),
            Phase::Failed(error) => (
                "warning",
                space::REPO_VIEW_OPEN_FILE_FAILED_ERROR,
                Some(error.clone()),
            ),
            Phase::Loading | Phase::Shown => ("warning", space::REPO_VIEW_MISSING_EMPTY, None),
        };
        let mut state = empty_state(t(cx, title, &[])).icon(icon).fill(true);
        if let Some(description) = description {
            state = state.description(description);
        }
        let error = format!("{}-viewer-error", self.spec.prefix);
        mark(error, div().size_full().child(state)).into_any_element()
    }
}

impl Render for FileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let save = cx.entity().downgrade();
        // Only the drawn tab renders, so it is the one that holds the key.
        self.save_key = self.editing(cx).then(|| {
            Commands::register(
                window,
                ShortcutId::FormSave,
                move |window, cx| {
                    save.update(cx, |view, cx| view.save(window, cx)).ok();
                },
                cx,
            )
        });
        // Find needs the editor on screen: the rendered markdown has none.
        let source = !(self.reading && self.is_markdown() && self.markdown.is_some());
        let shown = matches!(self.phase, Phase::Shown) && source;
        self.find_key = self.editor.as_ref().filter(|_| shown).map(|editor| {
            let editor = editor.downgrade();
            Commands::register(
                window,
                ShortcutId::ViewFind,
                move |window, cx| {
                    editor
                        .update(cx, |editor, cx| editor.open_search(window, cx))
                        .ok();
                },
                cx,
            )
        });
        // The save chord is a form one.
        let context = [KeyScope::View, KeyScope::Form]
            .iter()
            .filter_map(|scope| scope.key_context())
            .collect::<Vec<_>>()
            .join(" ");
        let root = pane_root(Ground::Base)
            .id("file-view")
            .key_context(context.as_str())
            .overflow_hidden();
        if !matches!(self.phase, Phase::Loading | Phase::Shown) {
            return root.child(self.unavailable(cx));
        }
        let prefix = self.spec.prefix;
        let root = root.on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if is_menu_key(&event.keystroke)
                && !(this.reading && this.is_markdown())
                && let Some(editor) = &this.editor
            {
                let caret = editor.read(cx).caret_bounds(cx);
                let at = caret.map_or(this.editor_at.get().origin, |caret| caret.bottom_left());
                this.blame_menu(at, window, cx);
            }
        }));
        let annotation = self
            .annotation
            .clone()
            .map(|text| mark("editor-blame", sr_only(text)));
        let body = match (&self.markdown, &self.editor) {
            (Some(markdown), _) if self.reading && self.is_markdown() => {
                Some(markdown.clone().into_any_element())
            }
            (_, Some(editor)) => Some(
                mark(
                    format!("{prefix}-editor"),
                    div()
                        .relative()
                        .size_full()
                        .child(editor.clone())
                        .child(bounds_probe(self.editor_at.clone()))
                        .children(annotation),
                )
                .into_any_element(),
            ),
            _ => None,
        };
        root.children(self.toolbar(cx))
            .children(self.strips(cx))
            .child(div().flex_1().min_h_0().children(body))
    }
}

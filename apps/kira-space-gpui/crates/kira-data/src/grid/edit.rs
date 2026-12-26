//! Staging, the in-cell editor, paste and the commit with its conflict and lost-reply paths.

use kira_core::view::confirm::ask_either_view;
use std::rc::Rc;

use gpui::{
    AppContext as _, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use gpui_component::input::{IndentInline, InputEvent, OutdentInline, TextareaState};
use kira_core::dialogs::confirm::Question;
use kira_grid::{Pos, Selection, parse_delimited};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::Connections;
use kira_studio::committed;
use kira_studio::data::{self, Scope};
use kira_studio::pending::{PasteTarget, RowIndex, Verdict};
use kira_studio::view_op::Move;
use kira_ui::forms::cell_textarea;
use kira_wire::model::MutationRowOp;

use super::DataView;
use super::preview::Preview;
use super::source::column_order;
use crate::paged::PageHost as _;
use crate::view::{detail, say, say_with};

#[derive(Clone, Copy)]
pub(crate) enum Done {
    Commit,
    Cancel,
    /// Tab commits and steps to the next cell, Shift+Tab to the one before.
    Tab {
        back: bool,
    },
}

/// The input drawn over the edited cell.
pub(crate) struct CellEditor {
    testid: &'static str,
    input: Entity<TextareaState>,
    _subscription: Subscription,
}

impl EventEmitter<Done> for CellEditor {}

impl CellEditor {
    fn new(testid: &'static str, value: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Enter commits; Shift+Enter breaks the line.
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .submit_on_enter(true)
                .soft_wrap(false)
                .default_value(value.to_owned())
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(
                event,
                InputEvent::PressEnter { shift: false, .. } | InputEvent::Blur
            ) {
                cx.emit(Done::Commit);
            }
        });
        Self {
            testid,
            input,
            _subscription: subscription,
        }
    }
}

impl Render for CellEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = cell_textarea(self.testid, &self.input);
        div()
            .size_full()
            .capture_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.key == "escape" {
                    cx.stop_propagation();
                    cx.emit(Done::Cancel);
                } else if key.key == "enter" && !key.modifiers.shift {
                    // A submitting Enter propagates, and would then type its newline.
                    cx.stop_propagation();
                }
            }))
            // The input binds Tab to indent, which would type spaces into the value.
            .capture_action(cx.listener(|_, _: &IndentInline, _, cx| {
                cx.stop_propagation();
                cx.emit(Done::Tab { back: false });
            }))
            .capture_action(cx.listener(|_, _: &OutdentInline, _, cx| {
                cx.stop_propagation();
                cx.emit(Done::Tab { back: true });
            }))
            .child(field)
    }
}

struct Open {
    row: usize,
    column: usize,
    editor: Entity<CellEditor>,
    _subscription: Subscription,
}

#[derive(Default)]
pub(crate) struct EditState {
    open: Option<Open>,
    /// The last refused action, shown over the grid.
    pub(crate) error: Option<String>,
    pub(crate) committing: bool,
    /// The last commit may have applied: the next one settles the staged set first.
    unreconciled: bool,
    pub(crate) preview: Option<Preview>,
}

impl EditState {
    /// Drops an open editor: its row is gone.
    pub(crate) fn clear(&mut self, grid: &Entity<kira_grid::GridView>, cx: &mut Context<DataView>) {
        if self.open.take().is_some() {
            grid.update(cx, |grid, cx| grid.set_editor(None, cx));
        }
    }
}

impl DataView {
    pub(super) fn writable(&self, cx: &mut gpui::App) -> bool {
        // Masked values must never commit: the preview locks every edit.
        self.connection_writable(cx) && !self.stale(cx) && !self.privacy.on()
    }

    /// The connection takes writes at all, whatever its link state.
    pub(super) fn connection_writable(&self, cx: &mut gpui::App) -> bool {
        let all = Connections::shared(cx);
        let all = all.read(cx);
        let read_only = all.record(&self.connection_id).is_some_and(|r| r.read_only);
        all.has_cap(&self.connection_id, "writable") && !read_only
    }

    pub(super) fn has_cap(&self, cap: &str, cx: &mut gpui::App) -> bool {
        let all = Connections::shared(cx);
        all.read(cx).has_cap(&self.connection_id, cap)
    }

    /// A new row needs no key; nothing may be staged against operations on the wire.
    pub(super) fn can_insert(&self, cx: &mut gpui::App) -> bool {
        self.writable(cx) && !self.edit.committing
    }

    pub(super) fn can_edit(&self, cx: &mut gpui::App) -> bool {
        self.can_insert(cx) && self.rows.as_ref().is_some_and(|r| r.has_primary_key())
    }

    pub(super) fn can_delete(&self, cx: &mut gpui::App) -> bool {
        self.can_edit(cx) && self.has_cap("canDelete", cx)
    }

    /// Display order to page column index.
    pub(super) fn order(&self) -> Vec<usize> {
        self.rows.as_ref().map_or_else(Vec::new, |rows| {
            column_order(rows.page(), &self.column_order)
        })
    }

    pub(super) fn page_rows(&self) -> usize {
        self.rows.as_ref().map_or(0, |r| r.page().row_count)
    }

    pub(super) fn column_name(&self, column: usize) -> Option<String> {
        let page = self.rows.as_ref()?.page();
        let source = *self.order().get(column)?;
        Some(page.columns.get(source)?.name.clone())
    }

    /// The staged or loaded value shown at a cell, `None` for NULL.
    pub(super) fn value_at(&self, row: usize, column: usize) -> Option<String> {
        self.value_of(row, *self.order().get(column)?)
    }

    /// [`Self::value_at`] by page column.
    pub(super) fn value_of(&self, row: usize, source: usize) -> Option<String> {
        let rows = self.rows.as_ref()?;
        let page = rows.page();
        let name = &page.columns.get(source)?.name;
        if let Some(at) = row.checked_sub(page.row_count) {
            let insert = self.pending.inserts().get(at)?;
            let found = insert.values.0.iter().find(|(n, _)| n == name);
            return found.and_then(|(_, v)| v.clone());
        }
        if let Some(staged) = self.pending.staged(rows, row, name) {
            return staged.clone();
        }
        let chunk = page.chunks.get(source)?;
        (!chunk.is_null(row)).then(|| chunk.text(row).into_owned())
    }

    pub(super) fn begin_edit(
        &mut self,
        row: u64,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at_display = row;
        let row = self.data_row(row);
        let allowed = if row < self.page_rows() {
            self.can_edit(cx)
        } else {
            self.can_insert(cx)
        };
        if !allowed {
            return;
        }
        // Moving to another cell commits the one being typed, as leaving an input does.
        self.end_edit(true, window, cx);
        let Some((rows, source)) = self.source_column(column) else {
            return;
        };
        let described = &rows.page().columns[source];
        let existing = row < rows.page().row_count;
        if described.generated || (existing && self.pending.is_deleted(&rows, row)) {
            return;
        }
        // A cut value would be written back as its prefix.
        if existing && rows.page().chunks[source].is_truncated(row) {
            self.edit.error = Some(say(studio::GRID_EDIT_NOT_STAGED_ERROR, cx).to_string());
            cx.notify();
            return;
        }
        let value = self.value_at(row, column).unwrap_or_default();
        let testid = if existing {
            "grid-cell-input"
        } else {
            "grid-cell-insert-input"
        };
        let editor = cx.new(|cx| CellEditor::new(testid, &value, window, cx));
        let subscription =
            cx.subscribe_in(&editor, window, |view, _, done, window, cx| match done {
                Done::Commit => view.end_edit(true, window, cx),
                Done::Cancel => view.end_edit(false, window, cx),
                Done::Tab { back } => view.tab_from_editor(*back, window, cx),
            });
        let at = Pos {
            row: at_display,
            column,
        };
        let view = editor.clone().into();
        self.grid
            .update(cx, |grid, cx| grid.set_editor(Some((at, view)), cx));
        self.edit.open = Some(Open {
            row,
            column,
            editor,
            _subscription: subscription,
        });
        cx.notify();
    }

    pub(super) fn end_edit(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.edit.open.take() else {
            return;
        };
        let typed = open.editor.read(cx).input.read(cx).value().to_string();
        let grid = self.grid.clone();
        grid.update(cx, |grid, cx| {
            grid.set_editor(None, cx);
            grid.focus(window, cx);
        });
        // An untouched NULL stays NULL rather than becoming the empty string.
        let unchanged = typed.is_empty() && self.value_at(open.row, open.column).is_none();
        if keep && !unchanged {
            self.stage(open.row, open.column, Some(typed), cx);
        }
    }

    /// Commits the open editor and steps on. Insert cells are inputs, so the next one opens.
    fn tab_from_editor(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((row, column)) = self.edit.open.as_ref().map(|o| (o.row, o.column)) else {
            return;
        };
        if let Some(row) = self.display_row(row) {
            let at = Pos {
                row: row as u64,
                column,
            };
            self.grid
                .update(cx, |grid, cx| grid.select(Selection::cell(at), cx));
        }
        self.end_edit(true, window, cx);
        let inserting = row >= self.page_rows();
        while self.grid.update(cx, |grid, cx| grid.step_cell(back, cx)) && inserting {
            // An insert row's gutter and computed columns take no input: step past them.
            let Selection::Cells { head, .. } = *self.grid.read(cx).selection() else {
                continue;
            };
            if self.data_row(head.row) < self.page_rows() {
                return;
            }
            if !self.generated(head.column) {
                self.begin_edit(head.row, head.column, window, cx);
                return;
            }
        }
    }

    fn generated(&self, column: usize) -> bool {
        self.source_column(column)
            .is_some_and(|(rows, source)| rows.page().columns[source].generated)
    }

    /// Drops an editor whose page is going away, and says so when it held typed text.
    pub(super) fn drop_editor(&mut self, cx: &mut Context<Self>) {
        let typed = self.edit.open.as_ref().is_some_and(|open| {
            let typed = open.editor.read(cx).input.read(cx).value();
            let held = self.value_at(open.row, open.column).unwrap_or_default();
            typed.as_ref() != held.as_str()
        });
        if typed {
            self.edit.error = Some(say(studio::GRID_EDIT_NOT_STAGED_ERROR, cx).to_string());
        }
        self.edit.clear(&self.grid, cx);
    }

    /// Keeps the editor over its record once a search filter moved it. Hidden by the filter,
    /// what was typed is staged.
    pub(super) fn follow_editor(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.edit.open else {
            return;
        };
        let (row, column) = (open.row, open.column);
        let view: gpui::AnyView = open.editor.clone().into();
        if let Some(at) = self.display_row(row) {
            let at = Pos {
                row: at as u64,
                column,
            };
            self.grid
                .update(cx, |grid, cx| grid.set_editor(Some((at, view)), cx));
            return;
        }
        let typed = open.editor.read(cx).input.read(cx).value().to_string();
        self.edit.clear(&self.grid, cx);
        if !(typed.is_empty() && self.value_at(row, column).is_none()) {
            self.stage(row, column, Some(typed), cx);
        }
    }

    pub(super) fn stage(
        &mut self,
        row: usize,
        column: usize,
        value: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (Some(rows), Some(name)) = (self.rows.clone(), self.column_name(column)) else {
            return;
        };
        if self.edit.committing {
            return;
        }
        if let Some(at) = row.checked_sub(rows.page().row_count) {
            if let Some(id) = self.pending.inserts().get(at).map(|i| i.id) {
                self.pending.set_insert(id, &name, value);
            }
        } else {
            self.pending.stage(&rows, row, &name, value);
        }
        self.edit.error = None;
        self.redraw(true, cx);
    }

    /// The loaded rows and the page column drawn at `column`.
    pub(super) fn source_column(&self, column: usize) -> Option<(Rc<RowIndex>, usize)> {
        Some((self.rows.clone()?, *self.order().get(column)?))
    }

    /// Stages NULL in a cell, or says why the column refuses it.
    pub(super) fn set_null(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        let Some((rows, source)) = self.source_column(column) else {
            return;
        };
        let described = &rows.page().columns[source];
        if !self.can_edit(cx) || described.generated {
            return;
        }
        if !described.nullable {
            let args = [("columns", Arg::from(described.name.as_str()))];
            self.edit.error = Some(say_with(studio::GRID_SET_NULL_ERROR, &args, cx));
            cx.notify();
            return;
        }
        self.stage(row, column, None, cx);
    }

    /// Delete over cells sets them to NULL. A row selection wants the row delete chord.
    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone() else {
            return;
        };
        let grid = self.grid.read(cx);
        let count = grid.source().row_count();
        let columns = grid.source().columns().len();
        let selection = grid.selection().clone();
        if matches!(selection, Selection::Rows { .. }) || !self.can_edit(cx) {
            return;
        }
        let marked: Vec<usize> = selection
            .rows(count)
            .into_iter()
            .map(|r| self.data_row(r))
            .collect();
        let order = self.order();
        let (mut cleared, mut refused) = (Vec::new(), Vec::new());
        for column in selection.columns(columns) {
            let Some(described) = order.get(column).map(|&c| &rows.page().columns[c]) else {
                continue;
            };
            if described.generated {
                continue;
            }
            let into = if described.nullable {
                &mut cleared
            } else {
                &mut refused
            };
            into.push(described.name.clone());
        }
        self.pending.stage_nulls(&rows, &marked, &cleared);
        self.edit.error = (!refused.is_empty()).then(|| {
            let args = [("columns", Arg::from(refused.join(", ").as_str()))];
            say_with(studio::GRID_SET_NULL_ERROR, &args, cx)
        });
        self.redraw(true, cx);
    }

    /// Marks page rows for delete and discards inserted ones.
    pub(super) fn delete_rows(&mut self, marked: &[usize], cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone().filter(|_| !self.edit.committing) else {
            return;
        };
        let base = rows.page().row_count;
        let inserted: Vec<u64> = marked
            .iter()
            .filter_map(|&r| r.checked_sub(base))
            .filter_map(|at| self.pending.inserts().get(at).map(|i| i.id))
            .collect();
        for id in inserted {
            self.pending.discard_insert(id);
        }
        if self.can_delete(cx) {
            let existing: Vec<usize> = marked.iter().copied().filter(|&r| r < base).collect();
            self.pending.delete(&rows, &existing);
        }
        self.redraw(true, cx);
    }

    pub(super) fn duplicate_rows(&mut self, marked: &[usize], cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone().filter(|_| !self.edit.committing) else {
            return;
        };
        for &row in marked.iter().filter(|&&r| r < rows.page().row_count) {
            self.pending.duplicate(&rows, row);
        }
        self.redraw(true, cx);
    }

    pub(super) fn revert_rows(&mut self, marked: &[usize], cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone().filter(|_| !self.edit.committing) else {
            return;
        };
        for &row in marked {
            self.pending.revert_row(&rows, row);
        }
        self.redraw(true, cx);
    }

    pub(super) fn add_row(&mut self, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone().filter(|_| self.can_insert(cx)) else {
            return;
        };
        let columns = rows.page().columns.iter().filter(|c| !c.generated);
        self.pending.add_insert(columns.map(|c| c.name.as_str()));
        self.redraw(true, cx);
        let added = rows.page().row_count + self.pending.inserts().len() - 1;
        let Some(row) = self.display_row(added) else {
            return;
        };
        let at = Pos {
            row: row as u64,
            column: 0,
        };
        self.grid.update(cx, |grid, cx| {
            grid.select(Selection::cell(at), cx);
            grid.show_cell(at, cx);
        });
    }

    pub(super) fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone() else {
            return;
        };
        if !self.can_edit(cx) {
            return;
        }
        let Some(pasted) = cx
            .read_from_clipboard()
            .and_then(|item: ClipboardItem| item.text())
        else {
            return;
        };
        let parsed = parse_delimited(&pasted);
        let page_rows = rows.page().row_count;
        let grid = self.grid.read(cx);
        let count = grid.source().row_count();
        let shown = self.shown.as_deref().map(Vec::as_slice);
        let target = match grid.selection() {
            selection @ Selection::Rows { .. } => {
                let marked = selection.rows(count).into_iter();
                PasteTarget::rows(marked.map(|r| self.data_row(r)).collect(), page_rows)
            }
            Selection::Cells { anchor, head } => {
                let row = self.data_row(anchor.row.min(head.row));
                PasteTarget::block(row, anchor.column.min(head.column), shown, page_rows)
            }
            // Nothing says where a paste would start.
            Selection::None | Selection::Columns { .. } => return,
        };
        let names: Vec<String> = self
            .order()
            .iter()
            .map(|&c| rows.page().columns[c].name.clone())
            .collect();
        self.pending.paste(&rows, &names, &target, &parsed);
        self.redraw(true, cx);
    }

    pub(super) fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.committing {
            return;
        }
        self.end_edit(false, window, cx);
        self.pending = Default::default();
        self.edit.unreconciled = false;
        self.edit.error = None;
        self.redraw(true, cx);
    }

    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.committing || self.stale(cx) {
            return;
        }
        self.end_edit(true, window, cx);
        if self.edit.unreconciled {
            self.edit.committing = true;
            self.reconcile(None, window, cx);
            return;
        }
        let ops = self.pending.plan(true);
        if ops.is_empty() {
            return;
        }
        self.edit.committing = true;
        self.edit.preview = None;
        self.send(ops, window, cx);
    }

    fn send(&mut self, ops: Vec<MutationRowOp>, window: &mut Window, cx: &mut Context<Self>) {
        let (by, scope) = (cx.entity_id(), Some(Scope::Pages));
        let (tab_id, at, path) = (&self.tab_id, &self.connection_id, &self.path);
        let reply = committed::mutate(by, tab_id, at, path, &ops, scope, cx);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            // `Err` only when the app is on its way out.
            let Ok(reply) = reply.await else { return };
            this.update_in(cx, |view, window, cx| match reply {
                Ok(_) => view.committed(window, cx),
                Err(error) if detail(&error, "outcomeUnknown") => {
                    view.edit.unreconciled = true;
                    view.reconcile(Some(error.message), window, cx);
                }
                Err(error) if error.code == "E_CONFLICT" && detail(&error, "changed") => {
                    view.overwrite(&error.message, window, cx);
                }
                Err(error) => view.refused(error.message, cx),
            })
            .ok();
        })
        .detach();
    }

    fn refused(&mut self, message: String, cx: &mut Context<Self>) {
        self.edit.committing = false;
        self.edit.error = Some(message);
        cx.notify();
    }

    /// Asks, and treats a window that cannot ask as a refused write.
    fn ask(
        &mut self,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
        answer: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let message = question.message.clone();
        if !ask_either_view(question, window, cx, answer) {
            self.refused(message, cx);
        }
    }

    /// The server saw a changed row: confirming resends without the guards.
    fn overwrite(&mut self, detail: &str, window: &mut Window, cx: &mut Context<Self>) {
        let body = say(studio::COMMON_OVERWRITE_CONFIRM_BODY, cx);
        let question = Question::danger(
            say(studio::COMMON_OVERWRITE_CONFIRM_TITLE, cx).to_string(),
            format!("{detail} {body}"),
            say(common::ACTION_OVERWRITE_LABEL, cx).to_string(),
        );
        self.ask(question, window, cx, |view, yes, window, cx| {
            let ops = view.pending.plan(false);
            if yes && !ops.is_empty() {
                view.send(ops, window, cx);
            } else {
                view.edit.committing = false;
                cx.notify();
            }
        });
    }

    fn committed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending = Default::default();
        self.edit.error = None;
        self.reload_after_mutation(window, cx, |view, _, _, cx| {
            view.edit.committing = false;
            cx.notify();
        });
    }

    /// Reads the page again, past the cached one. A page a delete emptied steps back one.
    fn reload_after_mutation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.edit.error = None;
        let dropped = data::invalidate(&self.connection_id, &self.path, Some(Scope::Pages), cx);
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            // The cached page would answer the read, so it must be gone first.
            if let Err(error) = dropped.await {
                handle
                    .update(cx, |_, window, cx| {
                        this.update(cx, |view, cx| {
                            view.edit.error = Some(error.message);
                            then(view, false, window, cx);
                        })
                        .ok();
                    })
                    .ok();
                return;
            }
            this.update(cx, |view, cx| {
                let at = Move::to(view.page_index, view.page_size);
                let done = Box::new(move |view: &mut Self, landed, cx: &mut Context<Self>| {
                    if view.state.count.is_some() {
                        view.count(cx);
                    }
                    let settle: super::Then = Box::new(move |_, landed, cx| {
                        let entity = cx.entity();
                        cx.defer(move |cx| {
                            handle
                                .update(cx, |_, window, cx| {
                                    entity.update(cx, |view, cx| then(view, landed, window, cx));
                                })
                                .ok();
                        });
                    });
                    if landed && view.page_rows() == 0 && view.page_index > 0 {
                        // A delete emptied the page: what follows reads the one before it.
                        let back = Move::to(view.page_index - 1, view.page_size);
                        view.load_then(back, Some(settle), cx);
                    } else {
                        settle(view, landed, cx);
                    }
                });
                view.load_then(at, Some(done), cx);
            })
            .ok();
        })
        .detach();
    }

    /// Settles the staged set against the table after a lost reply.
    fn reconcile(&mut self, cause: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_after_mutation(window, cx, move |view, landed, window, cx| {
            let rows = view.rows.clone().filter(|_| landed);
            let Some(rows) = rows else {
                let read = view.state.error.as_ref().map(|e| e.message.clone());
                let error =
                    view.edit.error.take().or(read).unwrap_or_else(|| {
                        say(studio::COMMON_CONNECTION_LOST_ERROR, cx).to_string()
                    });
                let args = [("error", Arg::from(error.as_str()))];
                let failed = say_with(studio::GRID_COMMIT_UNKNOWN_RELOAD_FAILED_ERROR, &args, cx);
                view.refused(join(cause, failed), cx);
                return;
            };
            let verdict = view.pending.settle(&rows);
            match verdict.keep_unresolved() {
                Some(keep) => view.settled(&verdict, keep, cause, cx),
                None => view.ask_keep(verdict, cause, window, cx),
            }
        });
    }

    fn settled(
        &mut self,
        verdict: &Verdict,
        keep: bool,
        cause: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !keep {
            self.pending.drop_unresolved(&verdict.unresolved);
        }
        self.edit.unreconciled = false;
        self.edit.committing = false;
        self.edit.error = cause;
        self.redraw(true, cx);
    }

    fn ask_keep(
        &mut self,
        verdict: Verdict,
        cause: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = [("count", Arg::from(verdict.unresolved.len() as i64))];
        let question = Question::danger(
            say(studio::GRID_COMMIT_UNKNOWN_TITLE, cx).to_string(),
            say_with(studio::GRID_COMMIT_UNKNOWN_BODY, &count, cx),
            say(studio::GRID_COMMIT_UNKNOWN_CONFIRM, cx).to_string(),
        );
        // Confirming discards.
        self.ask(question, window, cx, move |view, yes, _, cx| {
            view.settled(&verdict, !yes, cause, cx);
        });
    }
}

fn join(first: Option<String>, second: String) -> String {
    match first {
        Some(first) => format!("{first} {second}"),
        None => second,
    }
}

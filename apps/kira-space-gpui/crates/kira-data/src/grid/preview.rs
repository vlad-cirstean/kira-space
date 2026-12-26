//! What a commit would do: each staged cell as a diff, or the statements as SQL.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, SharedString, Window, div, px};
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_editor::{DiffView, Editor, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::pending::CellDiff;
use kira_studio::{beautify, data};
use kira_ui::controls::muted;
use kira_ui::controls::{ButtonVariant, action_button, badge};
use kira_ui::controls::{InlineKind, inline_state};
use kira_ui::forms::{ToggleItem, toggle_group};
use kira_ui::list::list_box;
use kira_ui::list::{ListHandle, ListRow, Roving, roving};
use kira_ui::list::{RowLook, list_row};
use kira_ui::scale::Radius;
use kira_ui::scale::{Height, PREVIEW_BOX_H};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{Space, Width};
use kira_ui::{column, row};
use kira_ui::{icon, mark, text};

use super::DataView;
use crate::view::say;

const CHANGES: &str = "changes";
const SQL: &str = "sql";

pub(crate) struct Preview {
    /// The view picked; with no edited cell the SQL shows whatever it says.
    tab: &'static str,
    selected: Option<String>,
    rows: ListHandle,
    diff: Option<Diff>,
    sql: Sql,
    editor: Entity<Editor>,
}

/// What the SQL view shows; `Ready` is the editor.
enum Sql {
    Loading,
    None,
    Failed(SharedString),
    Ready,
}

/// The diff of one cell, rebuilt when the cell or its values change.
struct Diff {
    cell: CellDiff,
    view: Entity<DiffView>,
}

/// The two sides of a cell. JSON documents are indented when every side that is not NULL parses.
fn sides(cell: &CellDiff) -> (String, String, EditorLanguage) {
    let pretty = |side: &Option<String>| match side {
        None => Some(String::new()),
        Some(side) => beautify::indent_json(side).filter(|s| s.starts_with(['{', '['])),
    };
    match (pretty(&cell.before), pretty(&cell.after)) {
        (Some(before), Some(after)) => (before, after, EditorLanguage::Json),
        _ => (
            cell.before.clone().unwrap_or_default(),
            cell.after.clone().unwrap_or_default(),
            EditorLanguage::Text,
        ),
    }
}

impl DataView {
    pub(super) fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.preview.take().is_some() {
            cx.notify();
            return;
        }
        let options = EditorOptions {
            language: EditorLanguage::Sql,
            readonly: true,
            flush: true,
            ..EditorOptions::default()
        };
        let ops = self.pending.plan(false);
        self.edit.preview = Some(Preview {
            sql: if ops.is_empty() {
                Sql::None
            } else {
                Sql::Loading
            },
            tab: CHANGES,
            selected: None,
            rows: ListHandle::new(),
            diff: None,
            editor: Editor::new(options, String::new(), window, cx),
        });
        cx.notify();
        if ops.is_empty() {
            return;
        }
        let reply = data::preview(&self.connection_id, &self.path, &ops, cx);
        cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            this.update_in(cx, |view, window, cx| {
                let Some(preview) = &mut view.edit.preview else {
                    return;
                };
                preview.sql = match reply {
                    Ok(statements) if statements.is_empty() => Sql::None,
                    Ok(statements) => {
                        let shown = format!("{};", statements.join(";\n\n"));
                        preview
                            .editor
                            .update(cx, |editor, cx| editor.set_text(shown, window, cx));
                        Sql::Ready
                    }
                    Err(error) => Sql::Failed(error.message.into()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn preview_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.edit.preview.as_ref()?;
        let null = say(studio::COMMON_NULL_VALUE_LABEL, cx);
        let cells = self.pending.diffs(&null);
        let view = cx.entity();
        let close = action_button("preview-command-close")
            .icon("close")
            .variant(ButtonVariant::Toolbar)
            .on_press({
                let view = view.clone();
                move |window, cx| view.update(cx, |view, cx| view.toggle_preview(window, cx))
            });
        let title = text(say(common::CHANGES_PENDING_TITLE, cx));
        let head = row(Space::S0)
            .justify_between()
            .pad_x(Space::S4)
            .child(title)
            .child(close);
        let tab = self.edit.preview.as_ref().map_or(SQL, |p| p.tab);
        let tab = if cells.is_empty() { SQL } else { tab };
        let mut panel = column(Space::S0).wide(Width::W120).child(head);
        if !cells.is_empty() {
            let item = |value: &str, label: SharedString| ToggleItem {
                value: value.to_owned().into(),
                label,
                icon: None,
            };
            let items = vec![
                item(CHANGES, say(common::CHANGES_LABEL, cx)),
                item(SQL, say(studio::CELL_EDITOR_FORMAT_SQL_LABEL, cx)),
            ];
            let group = toggle_group("preview-command-view", items, vec![tab.into()]).on_change(
                move |chosen, _, cx| {
                    let tab = chosen.first().map(SharedString::as_ref);
                    // Pressing the shown view again clears a toggle group; keep it.
                    let Some(tab) = [CHANGES, SQL].into_iter().find(|t| Some(*t) == tab) else {
                        return;
                    };
                    view.update(cx, |view, cx| {
                        if let Some(preview) = &mut view.edit.preview {
                            preview.tab = tab;
                        }
                        cx.notify();
                    });
                },
            );
            panel = panel.child(div().pad_x(Space::S4).child(group));
        }
        let body = if tab == CHANGES {
            self.changes(&cells, cx)
        } else {
            self.sql_body(cx)?
        };
        Some(mark("preview-command-panel", panel.child(body)).into_any_element())
    }

    fn sql_body(&self, cx: &App) -> Option<AnyElement> {
        let preview = self.edit.preview.as_ref()?;
        let note = |kind, message: SharedString| {
            inline_state(kind).child(text(message)).into_any_element()
        };
        Some(match &preview.sql {
            Sql::Loading => query_state(QueryVariant::Inline, QueryState::Loading, cx).element(),
            Sql::None => note(
                InlineKind::Empty,
                say(studio::GRID_PREVIEW_COMMAND_EMPTY, cx),
            ),
            Sql::Failed(error) => {
                let state = QueryState::Failed {
                    message: error.clone(),
                    retry: None,
                };
                query_state(QueryVariant::Inline, state, cx)
                    .error_testid("preview-command-error")
                    .element()
            }
            Sql::Ready => div()
                .h(px(PREVIEW_BOX_H))
                .child(preview.editor.clone())
                .into_any_element(),
        })
    }

    fn changes(&mut self, cells: &[CellDiff], cx: &mut Context<Self>) -> AnyElement {
        let wanted = self.edit.preview.as_ref().and_then(|p| p.selected.clone());
        let shown = cells
            .iter()
            .find(|c| Some(&c.id) == wanted.as_ref())
            .or_else(|| cells.first())
            .cloned();
        let mut list = list_box("pending-diff-list", Height::ListShort).bare();
        let keys = self.diff_keys(cells, cx);
        for cell in cells {
            list = list.child(self.changed_cell(cell, shown.as_ref(), &keys, cx));
        }
        let keyed = div()
            .on_key_down(move |event, window, cx| keys.key_down(event, window, cx))
            .child(list);
        let mut body = column(Space::S0).child(mark("pending-diff-list", keyed));
        let diff = shown.map(|cell| {
            let kept = self
                .edit
                .preview
                .as_ref()
                .and_then(|p| p.diff.as_ref())
                .filter(|d| d.cell == cell)
                .map(|d| d.view.clone());
            let view = kept.unwrap_or_else(|| {
                let (before, after, language) = sides(&cell);
                let view = cx.new(|cx| {
                    DiffView::new(before, after, language, cx)
                        .with_fixed_font()
                        .wrapped()
                });
                if let Some(preview) = &mut self.edit.preview {
                    let view = view.clone();
                    preview.diff = Some(Diff {
                        cell: cell.clone(),
                        view,
                    });
                }
                view
            });
            let (before, after, _) = sides(&cell);
            mark("pending-diff", div().h(px(PREVIEW_BOX_H)).child(view))
                .data("kira-diff-original-text", before)
                .data("kira-diff-modified-text", after)
        });
        body = body.children(diff);
        body.into_any_element()
    }

    /// One Tab stop over the changed cells; the arrows choose which diff shows.
    fn diff_keys(&self, cells: &[CellDiff], cx: &mut Context<Self>) -> Roving {
        let handle = self.edit.preview.as_ref().map(|p| p.rows.clone());
        let ids: Vec<String> = cells.iter().map(|c| c.id.clone()).collect();
        let listed: Vec<ListRow> = ids
            .iter()
            .map(|id| ListRow::new(id.clone(), "pending-diff-item"))
            .collect();
        let view = cx.entity();
        let pick = move |at: usize, _: &mut Window, cx: &mut App| {
            let Some(id) = ids.get(at).cloned() else {
                return;
            };
            view.update(cx, |view, cx| view.choose_diff(id, cx));
        };
        roving(listed, &handle.unwrap_or_default())
            .on_move(pick.clone())
            .on_select(pick)
    }

    fn choose_diff(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(preview) = &mut self.edit.preview {
            preview.selected = Some(id);
        }
        cx.notify();
    }

    fn changed_cell(
        &self,
        cell: &CellDiff,
        shown: Option<&CellDiff>,
        keys: &Roving,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = shown.is_some_and(|s| s.id == cell.id);
        let (view, id) = (cx.entity(), cell.id.clone());
        let stop = keys.stop(&cell.id, cx);
        let mut body = kira_ui::row(Space::S3)
            .child(muted(cell.key_label.clone()).font_data())
            .child(text(cell.column.clone()));
        if cell.before.is_none() || cell.after.is_none() {
            let null = |side: &Option<String>| {
                side.is_none().then(|| {
                    badge("pending-diff-null").label(say(studio::COMMON_NULL_VALUE_LABEL, cx))
                })
            };
            body = body
                .children(null(&cell.before))
                .child(icon("arrow-right"))
                .children(null(&cell.after));
        }
        let fill = colours::BG_INPUT.hsla();
        // The web's menu row: one control high, filled while chosen, hovered or focused.
        list_row("pending-diff-item", cell.column.clone())
            .focus_key(cell.id.clone())
            .focus_handle(&stop)
            .look(RowLook {
                ground: chosen.then_some(fill),
                hover: Some(fill),
                focus: Some(fill),
                radius: Some(Radius::Sm),
                plain_cursor: true,
                ..RowLook::default()
            })
            .inset(Space::S3)
            .height(Height::Control)
            .body(body)
            .data("column", cell.column.clone())
            .data("pressed", if chosen { "true" } else { "false" })
            .on_press(move |_, cx| {
                let id = id.clone();
                view.update(cx, |view, cx| view.choose_diff(id, cx));
            })
    }
}

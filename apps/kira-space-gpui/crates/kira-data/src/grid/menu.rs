//! The cell, row and header menus, their copy formats, and the command preview.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, ClipboardItem, Context, IntoElement, ParentElement as _,
    Pixels, Point, SharedString, Styled as _, WeakEntity, Window, div, px,
};
use kira_core::announce::announce;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::view::overlays::OverlayRegistry;
use kira_grid::{RowSnapshot, Selection, rows_to_csv, rows_to_insert, rows_to_json, rows_to_tsv};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::TypeClass;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::{mark, text};

use super::DataView;
use super::sql::qualified_name;
use super::tools::sort_by;
use crate::view::{counted, say};

fn item(id: &'static str, label: gpui::SharedString, run: impl Fn(&mut App) + 'static) -> MenuItem {
    let entry = Entry {
        id: id.into(),
        label,
        ..Entry::default()
    };
    MenuItem::item(entry, run)
}

fn with(mut item: MenuItem, shortcut: ShortcutId) -> MenuItem {
    if let MenuItem::Item { shortcut: slot, .. } = &mut item {
        *slot = Some(shortcut);
    }
    item
}

fn enabled(mut item: MenuItem, on: bool) -> MenuItem {
    if let MenuItem::Item { entry, .. } = &mut item {
        entry.disabled = !on;
    }
    item
}

fn danger(mut item: MenuItem) -> MenuItem {
    if let MenuItem::Item { danger, .. } = &mut item {
        *danger = true;
    }
    item
}

/// Runs `work` on the view once the window's current update ended: a menu item and a dialog answer
/// both arrive inside it. A closed window or view has nothing left to act on.
pub(super) fn on_view(
    view: WeakEntity<DataView>,
    handle: AnyWindowHandle,
    cx: &mut App,
    work: impl FnOnce(&mut DataView, &mut Window, &mut Context<DataView>) + 'static,
) {
    cx.defer(move |cx| {
        handle
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| work(view, window, cx)).ok();
            })
            .ok();
    });
}

/// Puts `text` on the clipboard and says so: a menu copy changes nothing on screen.
fn write_clipboard(text: String, said: SharedString, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    announce(said, cx);
}

/// What a copy of `rows` says: the cut cells when it holds any, `plain` else.
fn copied(rows: &[RowSnapshot], plain: Message, cx: &App) -> SharedString {
    let cut: usize = rows.iter().map(|r| r.truncated.len()).sum();
    if cut > 0 {
        counted(studio::COPY_TRUNCATED_ANNOUNCE, cut as i64, cx)
    } else {
        say(plain, cx)
    }
}

impl DataView {
    /// The keyboard copy is the grid's own; only its outcome is said here.
    pub(super) fn announce_selection(&self, cx: &mut Context<Self>) {
        let grid = self.grid.read(cx);
        let selection = grid.selection().clone();
        let rows = selection.rows(grid.source().row_count());
        let columns = selection.columns(grid.source().columns().len());
        let rows: Vec<usize> = rows.into_iter().map(|r| self.data_row(r)).collect();
        let snapshots = self.snapshots(&rows, &columns);
        let said = copied(&snapshots, studio::COPY_SELECTION_ANNOUNCE, cx);
        announce(said, cx);
        cx.notify();
    }

    /// A menu entry that runs on the view with its window.
    fn action(
        &self,
        id: &'static str,
        label: gpui::SharedString,
        window: &Window,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> MenuItem {
        let view = cx.entity().downgrade();
        let handle = window.window_handle();
        let run = Rc::new(run);
        item(id, label, move |cx| {
            let run = run.clone();
            on_view(view.clone(), handle, cx, move |view, window, cx| {
                run(view, window, cx);
            });
        })
    }

    pub(super) fn open_menu(
        &self,
        at: Point<Pixels>,
        items: Vec<MenuItem>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let handle = window.window_handle();
        if let Some(overlays) = OverlayRegistry::of(handle.window_id(), cx) {
            overlays
                .menu
                .update(cx, |menu, cx| menu.open_at(at, items, None, cx));
        }
    }

    /// The staged or loaded values of `rows`, in the `columns` shown.
    fn snapshots(&self, rows: &[usize], columns: &[usize]) -> Vec<RowSnapshot> {
        let Some(index) = &self.rows else {
            return Vec::new();
        };
        let page = index.page();
        let order = self.order();
        let names: Vec<String> = columns
            .iter()
            .filter_map(|&c| Some(page.columns.get(*order.get(c)?)?.name.clone()))
            .collect();
        rows.iter()
            .map(|&row| {
                let mut truncated = HashSet::new();
                let mut binary = HashSet::new();
                let values = columns
                    .iter()
                    .filter_map(|&c| {
                        let source = *order.get(c)?;
                        let described = page.columns.get(source)?;
                        if described.type_class == TypeClass::Binary {
                            binary.insert(described.name.clone());
                        }
                        let cut =
                            row < page.row_count && page.chunks.get(source)?.is_truncated(row);
                        if cut {
                            truncated.insert(described.name.clone());
                        }
                        Some(self.shown_at(row, c))
                    })
                    .collect();
                RowSnapshot {
                    columns: names.clone(),
                    values,
                    truncated,
                    binary,
                }
            })
            .collect()
    }

    pub(super) fn cell_menu(
        &mut self,
        row: u64,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = self.data_row(row);
        // Inside a selection of several cells the menu acts on all of its rows.
        let several = match self.grid.read(cx).selection() {
            Selection::None => false,
            Selection::Cells { anchor, head } => anchor != head,
            Selection::Rows { .. } | Selection::Columns { .. } => true,
        };
        let items = if several {
            self.row_items(row, window, cx)
        } else {
            self.cell_items(row, column, window, cx)
        };
        self.open_menu(at, items, window, cx);
    }

    fn cell_items(
        &mut self,
        row: usize,
        column: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let Some(name) = self.column_name(column) else {
            return Vec::new();
        };
        let shown = self.shown_at(row, column).unwrap_or_default();
        let snapshot = self.snapshots(&[row], &[column]);
        // One cell copies as the bare JSON value.
        let null = self.value_at(row, column).is_none();
        let json = serde_json::to_string(&(!null).then_some(&shown)).unwrap_or_default();
        let cell_said = copied(&snapshot, studio::COPY_CELL_ANNOUNCE, cx);
        let header_said = say(studio::COPY_WITH_HEADER_ANNOUNCE, cx);
        let json_said = copied(&snapshot, common::COPY_COPIED_JSON_ANNOUNCE, cx);
        let editable = self.can_edit(cx)
            && self.rows.as_ref().is_some_and(|rows| {
                let source = self.order().get(column).copied();
                let generated = source
                    .and_then(|c| rows.page().columns.get(c))
                    .is_none_or(|c| c.generated);
                let deleted = row < rows.page().row_count && self.pending.is_deleted(rows, row);
                !generated && !deleted
            });
        let copy = shown.clone();
        let headed = format!("{name}\n{shown}");
        let mut items = vec![
            with(
                item("copy", say(common::ACTION_COPY_LABEL, cx), move |cx| {
                    write_clipboard(copy.clone(), cell_said.clone(), cx);
                }),
                ShortcutId::GridCopy,
            ),
            item(
                "copy-with-header",
                say(studio::COPY_WITH_HEADER_LABEL, cx),
                move |cx| write_clipboard(headed.clone(), header_said.clone(), cx),
            ),
            item(
                "copy-as-json",
                say(common::ACTION_COPY_AS_JSON_LABEL, cx),
                move |cx| write_clipboard(json.clone(), json_said.clone(), cx),
            ),
        ];
        let paste = self.action(
            "paste",
            say(common::ACTION_PASTE_LABEL, cx),
            window,
            cx,
            |view, _, cx| view.paste(cx),
        );
        items.push(with(
            enabled(paste, self.can_edit(cx)),
            ShortcutId::GridPaste,
        ));
        items.push(MenuItem::Separator);
        let edit = self.action(
            "edit",
            say(common::ACTION_EDIT_LABEL, cx),
            window,
            cx,
            move |view, window, cx| view.begin_edit(row as u64, column, window, cx),
        );
        items.push(with(enabled(edit, editable), ShortcutId::GridEdit));
        let null = self.action(
            "set-null",
            say(studio::GRID_MENU_SET_NULL_LABEL, cx),
            window,
            cx,
            move |view, _, cx| view.set_null(row, column, cx),
        );
        items.push(enabled(null, editable));
        let delete = self.action(
            "delete-row",
            counted(studio::GRID_DELETE_ROWS_LABEL, 1, cx),
            window,
            cx,
            move |view, _, cx| view.delete_rows(&[row], cx),
        );
        items.push(with(
            danger(enabled(delete, self.can_delete(cx))),
            ShortcutId::GridDeleteRows,
        ));
        let filter = self.value_filter(row, column, cx);
        let ready = filter.is_some();
        let narrow = self.action(
            "filter-by-value",
            say(studio::GRID_MENU_FILTER_BY_VALUE_LABEL, cx),
            window,
            cx,
            move |view, window, cx| {
                // Replaces the filter: a narrowing, not a growing AND chain.
                if let Some(filter) = filter.clone() {
                    let sort = view.sort.clone();
                    view.set_query(Some(filter), sort, window, cx);
                    view.revert_query(window, cx);
                }
            },
        );
        items.push(enabled(narrow, ready));
        let jumps = self.nav_items(row, &name, window, cx);
        if !jumps.is_empty() {
            items.push(MenuItem::Separator);
            items.extend(jumps);
        }
        items
    }

    fn row_items(&mut self, row: usize, window: &Window, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let selected = self.selected_rows(cx);
        let marked = if selected.contains(&row) {
            selected
        } else {
            vec![row]
        };
        let all: Vec<usize> = (0..self.order().len()).collect();
        let snapshots = self.snapshots(&marked, &all);
        let (tsv, csv, json) = (
            rows_to_tsv(&snapshots),
            rows_to_csv(&snapshots),
            rows_to_json(&snapshots),
        );
        let writer = self.sql_writer(cx);
        let insert = rows_to_insert(&qualified_name(&self.path), &snapshots, &writer);
        let insert_said = copied(&snapshots, studio::COPY_INSERT_ANNOUNCE, cx);
        let tsv_said = copied(&snapshots, studio::COPY_TSV_ANNOUNCE, cx);
        let csv_said = copied(&snapshots, studio::COPY_CSV_ANNOUNCE, cx);
        let json_said = copied(&snapshots, common::COPY_COPIED_JSON_ANNOUNCE, cx);
        // The copy chord takes a row selection only: over cells it copies the cells.
        let by_rows = matches!(self.grid.read(cx).selection(), Selection::Rows { .. });
        let mut formats = vec![
            with(
                item(
                    "copy-rows-tsv",
                    say(studio::COPY_FORMAT_TSV_LABEL, cx),
                    move |cx| {
                        write_clipboard(tsv.clone(), tsv_said.clone(), cx);
                    },
                ),
                ShortcutId::GridCopy,
            ),
            item(
                "copy-rows-csv",
                say(studio::COPY_FORMAT_CSV_LABEL, cx),
                move |cx| {
                    write_clipboard(csv.clone(), csv_said.clone(), cx);
                },
            ),
            item(
                "copy-rows-json",
                say(common::COPY_FORMAT_JSON_LABEL, cx),
                move |cx| {
                    write_clipboard(json.clone(), json_said.clone(), cx);
                },
            ),
            item(
                "copy-rows-insert",
                say(studio::COPY_INSERT_LABEL, cx),
                move |cx| {
                    write_clipboard(insert.clone(), insert_said.clone(), cx);
                },
            ),
        ];
        if !by_rows && let Some(MenuItem::Item { shortcut, .. }) = formats.first_mut() {
            *shortcut = None;
        }
        let count = marked.len() as i64;
        let editable = self.can_edit(cx);
        let changed = !self.edit.committing
            && self.rows.as_ref().is_some_and(|rows| {
                marked
                    .iter()
                    .any(|&row| row >= rows.page().row_count || self.pending.row_changed(rows, row))
            });
        let rows = marked.clone();
        let duplicate = self.action(
            "duplicate-row",
            counted(studio::GRID_MENU_DUPLICATE_ROWS_LABEL, count, cx),
            window,
            cx,
            move |view, _, cx| view.duplicate_rows(&rows, cx),
        );
        let rows = marked.clone();
        let revert = self.action(
            "revert-row",
            counted(studio::GRID_MENU_REVERT_ROWS_LABEL, count, cx),
            window,
            cx,
            move |view, _, cx| view.revert_rows(&rows, cx),
        );
        let delete = self.action(
            "delete-row",
            counted(studio::GRID_DELETE_ROWS_LABEL, count, cx),
            window,
            cx,
            move |view, _, cx| view.delete_rows(&marked, cx),
        );
        vec![
            MenuItem::Submenu {
                entry: Entry {
                    id: "copy-rows".into(),
                    label: say(studio::COPY_ROWS_LABEL, cx),
                    ..Entry::default()
                },
                items: formats,
            },
            with(enabled(duplicate, editable), ShortcutId::GridDuplicateRows),
            enabled(revert, changed),
            with(
                danger(enabled(delete, self.can_delete(cx))),
                ShortcutId::GridDeleteRows,
            ),
        ]
    }

    pub(super) fn header_menu(
        &mut self,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.column_name(column) else {
            return;
        };
        let mut items = Vec::new();
        for (id, message, direction) in [
            ("sort-asc", studio::GRID_MENU_SORT_ASC_LABEL, "asc"),
            ("sort-desc", studio::GRID_MENU_SORT_DESC_LABEL, "desc"),
        ] {
            let by = name.clone();
            items.push(
                self.action(id, say(message, cx), window, cx, move |view, window, cx| {
                    let term = kira_wire::model::SortTerm {
                        column: by.clone(),
                        direction: direction.to_owned(),
                    };
                    view.set_sort(sort_by(vec![term]), window, cx);
                }),
            );
        }
        let clear = self.action(
            "clear-sort",
            say(studio::GRID_MENU_CLEAR_SORT_LABEL, cx),
            window,
            cx,
            |view, window, cx| view.set_sort(None, window, cx),
        );
        items.push(enabled(clear, self.sort.is_some()));
        items.push(MenuItem::Separator);
        let hidden = name.clone();
        items.push(self.action(
            "hide-column",
            say(studio::GRID_MENU_HIDE_COLUMN_LABEL, cx),
            window,
            cx,
            move |view, window, cx| view.hide_column(&hidden, window, cx),
        ));
        items.push(self.action(
            "show-all-columns",
            say(studio::GRID_MENU_SHOW_ALL_COLUMNS_LABEL, cx),
            window,
            cx,
            |view, window, cx| view.set_projection(None, window, cx),
        ));
        items.push(MenuItem::Separator);
        let named = name.clone();
        let named_said = say(studio::COPY_COLUMN_NAME_ANNOUNCE, cx);
        items.push(item(
            "copy-column-name",
            say(studio::COPY_COLUMN_NAME_LABEL, cx),
            move |cx| write_clipboard(named.clone(), named_said.clone(), cx),
        ));
        let count = self.shown.as_ref().map_or(self.page_rows(), |s| s.len());
        let values: Vec<String> = (0..count as u64)
            .map(|at| self.shown_at(self.data_row(at), column).unwrap_or_default())
            .collect();
        let values = values.join("\n");
        let values_said = say(studio::COPY_COLUMN_VALUES_ANNOUNCE, cx);
        items.push(with(
            item(
                "copy-column-values",
                say(studio::COPY_COLUMN_VALUES_LABEL, cx),
                move |cx| write_clipboard(values.clone(), values_said.clone(), cx),
            ),
            ShortcutId::GridCopy,
        ));
        items.push(MenuItem::Separator);
        items.push(self.mask_submenu(&name, window, cx));
        self.open_menu(at, items, window, cx);
    }

    /// The value as the grid shows it: what may leave the app.
    pub(super) fn shown_at(&self, row: usize, column: usize) -> Option<String> {
        let value = self.value_at(row, column)?;
        let masks = self.privacy.masks.as_ref();
        let masked = masks.and_then(|m| m.apply(&self.column_name(column)?, &value));
        Some(masked.unwrap_or(value))
    }

    pub(super) fn preview_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let statements = self.edit.preview.as_ref()?;
        let view = cx.entity();
        let close = action_button("preview-command-close")
            .icon("close")
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| view.update(cx, |view, cx| view.toggle_preview(cx)));
        let mut body = div().flex().flex_col().gap_1().p_2().max_h(px(240.0));
        if statements.is_empty() {
            let empty = say(studio::GRID_PREVIEW_COMMAND_EMPTY, cx);
            body = body.child(text(empty));
        }
        for statement in statements {
            body = body.child(text(statement.clone()));
        }
        let panel = div().flex().flex_col().child(close).child(body);
        Some(mark("preview-command-panel", panel).into_any_element())
    }
}

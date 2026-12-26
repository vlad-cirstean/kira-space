//! Foreign key navigation: the jump button, the menu entries and the referenced row preview.

use gpui::prelude::*;
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Global, Pixels, Point, SharedString, Task, Window,
    div, px,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::tabs::OpenTab;
use kira_core::view::dialog_host::run_later;
use kira_core::view::overlays::open_menu;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_core::view::tree_panel::density;
use kira_grid::{NavKind, Selection, SqlWriter as _};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::data::{self, Read};
use kira_studio::engine::EngineError;
use kira_studio::page::{Page, TabularPage, TypeClass};
use kira_studio::path::qualified_name;
use kira_studio::sql::ident_needs_quoting;
use kira_studio::view_op::Move;
use kira_ui::ScrollThumbs as _;
use kira_ui::controls::{BadgeVariant, ButtonVariant, Tone, action_button, badge, note};
use kira_ui::controls::{clipped_tip, medium_of};
use kira_ui::overlay::point_popover;
use kira_ui::panel::{ToolbarKind, toolbar};
use kira_ui::scale::RECORD_PREVIEW_H;
use kira_ui::table::{Cell, ColumnWidth, table, table_column, table_row};
use kira_ui::{KiraStyle as _, Space, Truncate, Width, column, row, text};
use kira_wire::model::ForeignKeyMeta;

use super::source::column_kind;
use super::{DataView, KIND, state_of};
use crate::view::{say, say_with};

/// The row count the preview asks for; the smallest page the engine accepts.
const PREVIEW_PAGE: i64 = 10;

/// Tabs opened to edit their referenced row, taken by the view once its first page lands.
#[derive(Default)]
pub(super) struct EditRequests(Vec<String>);

impl Global for EditRequests {}

impl EditRequests {
    pub(super) fn take(tab_id: &str, cx: &mut App) -> bool {
        let requests = &mut cx.default_global::<Self>().0;
        let before = requests.len();
        requests.retain(|id| id != tab_id);
        before != requests.len()
    }
}

/// Where a jump goes and what it keeps.
#[derive(Clone)]
pub(super) struct Target {
    path: String,
    filter: String,
    columns: Vec<String>,
}

enum State {
    Loading,
    Failed(String),
    Ready { page: Box<TabularPage>, more: bool },
}

pub(super) struct Preview {
    at: Point<Pixels>,
    target: Target,
    op_id: String,
    state: State,
    _read: Task<()>,
}

/// A number the filter may hold bare: no exponent, sign other than minus, or leading zero.
fn is_plain_number(value: &str) -> bool {
    let value = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = match value.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (value, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && (whole == "0" || !whole.starts_with('0')) && fraction.is_none_or(digits)
}

impl DataView {
    /// The condition selecting the rows `edge` links this one to. `None` when a source value is
    /// NULL, cut short or not on this page: no row to jump to.
    fn edge_target(&self, row: usize, edge: &ForeignKeyMeta, cx: &mut App) -> Option<Target> {
        let writer = self.sql_writer(cx);
        let mut parts = Vec::with_capacity(edge.columns.len());
        for (source, referenced) in edge.columns.iter().zip(&edge.referenced_columns) {
            let column = self.shown_column(source)?;
            if self.is_cut(row, column) {
                return None;
            }
            let value = self.value_at(row, column)?;
            let name = if ident_needs_quoting(referenced) {
                writer.ident(referenced)
            } else {
                referenced.clone()
            };
            let number = self.type_class(column) == Some(TypeClass::Number);
            let value = if number && is_plain_number(&value) {
                value
            } else {
                writer.literal(&value)
            };
            parts.push(format!("{name} = {value}"));
        }
        Some(Target {
            path: edge.referenced_path.clone(),
            filter: parts.join(" AND "),
            columns: edge.referenced_columns.clone(),
        })
    }

    fn shown_column(&self, name: &str) -> Option<usize> {
        (0..self.order().len()).find(|&at| self.column_name(at).as_deref() == Some(name))
    }

    fn type_class(&self, column: usize) -> Option<TypeClass> {
        let (rows, source) = self.source_column(column)?;
        Some(rows.page().columns.get(source)?.type_class)
    }

    /// The edges leaving `name`, or those arriving at it when it is a key.
    fn edges(&self, name: &str, kind: NavKind) -> Vec<ForeignKeyMeta> {
        let Some(meta) = self.meta.as_ref() else {
            return Vec::new();
        };
        match kind {
            NavKind::Fk => meta
                .foreign_keys
                .iter()
                .filter(|k| k.columns.iter().any(|c| c == name))
                .cloned()
                .collect(),
            NavKind::Pk if meta.primary_key.iter().any(|k| k == name) => meta.referenced_by.clone(),
            NavKind::Pk => Vec::new(),
        }
    }

    /// The FK entries of a cell's menu: go to, edit, then what references it.
    pub(super) fn nav_items(
        &self,
        row: usize,
        name: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let outbound = self.edges(name, NavKind::Fk);
        let handle = window.window_handle();
        let mut items = Vec::new();
        for (prefix, label, icon, edit) in [
            (
                "go-to-referenced",
                studio::GRID_MENU_GO_TO_REFERENCED_LABEL,
                "arrow-right",
                false,
            ),
            (
                "edit-referenced",
                studio::GRID_MENU_EDIT_REFERENCED_LABEL,
                "edit",
                true,
            ),
        ] {
            for edge in &outbound {
                let table = qualified_name(&edge.referenced_path);
                let entry = Entry {
                    id: format!("{prefix}-{}", edge.name).into(),
                    label: say_with(label, &[("table", Arg::from(table.as_str()))], cx).into(),
                    icon: Some(icon.into()),
                    ..Entry::default()
                };
                let target = self.edge_target(row, edge, cx);
                items.push(target_item(entry, target, edit, handle, cx));
            }
        }
        let inbound = self.inbound_items(row, name, window, cx);
        if !inbound.is_empty() {
            items.push(MenuItem::Submenu {
                entry: Entry {
                    id: "referenced-by".into(),
                    label: say(studio::DEFINITION_CONSTRAINT_TYPE_REFERENCED_BY_LABEL, cx),
                    icon: Some("references".into()),
                    ..Entry::default()
                },
                items: inbound,
            });
        }
        items
    }

    fn inbound_items(
        &self,
        row: usize,
        name: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let handle = window.window_handle();
        let mut items = Vec::new();
        for edge in self.edges(name, NavKind::Pk) {
            let label = format!(
                "{}.{}",
                qualified_name(&edge.referenced_path),
                edge.referenced_columns.join(", ")
            );
            let entry = Entry {
                id: format!("referenced-by-{}", edge.name).into(),
                label: label.into(),
                icon: Some("references".into()),
                ..Entry::default()
            };
            let target = self.edge_target(row, &edge, cx);
            items.push(target_item(entry, target, false, handle, cx));
        }
        items
    }

    /// A new tab on the target table, filtered to the linked rows.
    fn open_target(&mut self, target: &Target, edit: bool, cx: &mut Context<Self>) {
        let mut state = state_of(self.page_size, 0);
        if let Some(fields) = state.as_object_mut() {
            fields.insert("filter".into(), target.filter.clone().into());
        }
        let tab = OpenTab {
            kind: KIND.to_owned(),
            connection_id: Some(self.connection_id.clone()),
            path: target.path.clone(),
            state,
            workspace_id: None,
            reuse: false,
            preview: false,
            preview_cohort: false,
            replace: None,
        };
        let opened = self.tabs.update(cx, |tabs, cx| tabs.open(tab, cx));
        if edit {
            cx.default_global::<EditRequests>().0.push(opened.id);
        }
    }

    /// The jump button: one foreign key previews its row, several ask which first, a key lists
    /// what references it.
    pub(super) fn follow(
        &mut self,
        row: usize,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.column_name(column) else {
            return;
        };
        let edges = self.edges(&name, NavKind::Fk);
        if edges.is_empty() {
            // One referencing edge needs no choosing.
            if let [edge] = self.edges(&name, NavKind::Pk).as_slice() {
                if let Some(target) = self.edge_target(row, edge, cx) {
                    self.open_target(&target, false, cx);
                }
                return;
            }
            let items = self.inbound_items(row, &name, window, cx);
            open_menu(window, at, items, cx);
            return;
        }
        let targets: Vec<(String, Target)> = edges
            .iter()
            .filter_map(|edge| Some((edge.name.clone(), self.edge_target(row, edge, cx)?)))
            .collect();
        // Every edge's columns are NULL here: there is nothing to offer.
        if targets.is_empty() {
            return;
        }
        if let [(_, target)] = targets.as_slice() {
            self.open_preview(at, target.clone(), cx);
            return;
        }
        let handle = window.window_handle();
        let items = targets
            .into_iter()
            .map(|(edge, target)| {
                let entry = Entry {
                    id: format!("go-to-referenced-{edge}").into(),
                    label: qualified_name(&target.path).into(),
                    icon: Some("arrow-right".into()),
                    ..Entry::default()
                };
                let view = cx.entity().downgrade();
                MenuItem::item(entry, move |cx| {
                    let target = target.clone();
                    run_later(view.clone(), handle, cx, move |view, _, cx| {
                        view.open_preview(at, target, cx);
                    });
                })
            })
            .collect();
        open_menu(window, at, items, cx);
    }

    /// The first column of the first row that is not part of the key.
    /// Selects the first non-key cell of the first row, so the cell editor shows it.
    pub(super) fn select_first_value(&mut self, cx: &mut Context<Self>) {
        let Some(rows) = &self.rows else {
            return;
        };
        let columns = &rows.page().columns;
        let first = self
            .order()
            .iter()
            .position(|&source| columns.get(source).is_some_and(|c| !c.is_primary_key));
        if let Some(column) = first {
            let at = kira_grid::Pos { row: 0, column };
            self.grid
                .update(cx, |grid, cx| grid.select(Selection::cell(at), cx));
        }
    }

    fn open_preview(&mut self, at: Point<Pixels>, target: Target, cx: &mut Context<Self>) {
        self.close_preview(cx);
        let op_id = kira_core::ids::new_uuid();
        let read = Read {
            op_id: op_id.clone(),
            tab_id: self.tab_id.clone(),
            connection_id: self.connection_id.clone(),
            path: target.path.clone(),
            projection: None,
            filter: Some(target.filter.clone()),
            sort: None,
            page_size: PREVIEW_PAGE,
            cursor: Move::to(0, PREVIEW_PAGE).cursor,
        };
        let reply = data::read(&read, cx);
        let task = cx.spawn(async move |this, cx| {
            let reply = reply.await;
            this.update(cx, |view, cx| view.preview_landed(reply, cx))
                .ok();
        });
        self.fk_preview = Some(Preview {
            at,
            target,
            op_id,
            state: State::Loading,
            _read: task,
        });
        cx.notify();
    }

    fn preview_landed(&mut self, reply: Result<Page, EngineError>, cx: &mut Context<Self>) {
        let state = match reply {
            Ok(Page::Tabular(page)) => State::Ready {
                more: page.position.next_token.is_some(),
                page: Box::new(page),
            },
            Ok(other) => State::Failed(say_with(
                studio::GRID_FK_PREVIEW_UNEXPECTED_PAGE_ERROR,
                &[("kind", Arg::from(other.kind()))],
                cx,
            )),
            Err(error) => State::Failed(error.message),
        };
        if let Some(preview) = &mut self.fk_preview {
            preview.state = state;
        }
        cx.notify();
    }

    fn close_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(preview) = self.fk_preview.take() {
            if matches!(preview.state, State::Loading) {
                data::cancel(&preview.op_id, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn fk_preview_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let preview = self.fk_preview.as_ref()?;
        let table = qualified_name(&preview.target.path);
        let view = cx.entity();
        let target = preview.target.clone();
        let open = action_button("fk-preview-open")
            .icon("empty-window")
            .label(say(common::ACTION_OPEN_IN_NEW_TAB_LABEL, cx))
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| {
                view.update(cx, |view, cx| {
                    view.close_preview(cx);
                    view.open_target(&target, false, cx);
                });
            });
        let title = medium_of(clipped_tip("fk-preview-title", table.clone())).min_w_0();
        let mut head = toolbar().kind(ToolbarKind::Popover).child(title);
        let body = match &preview.state {
            State::Loading => query_state(QueryVariant::Inline, QueryState::Loading, cx).element(),
            State::Failed(message) => {
                let state = QueryState::Failed {
                    message: message.clone().into(),
                    retry: None,
                };
                query_state(QueryVariant::Inline, state, cx).element()
            }
            State::Ready { page, .. } if page.row_count == 0 => {
                let said = say_with(
                    studio::GRID_FK_PREVIEW_NO_MATCH_EMPTY,
                    &[("table", Arg::from(table.as_str()))],
                    cx,
                );
                let empty = QueryState::Empty {
                    glyph: "table",
                    title: said.into(),
                    hint: None,
                    testid: "fk-preview-empty",
                };
                query_state(QueryVariant::Inline, empty, cx).element()
            }
            State::Ready { page, more } => {
                if *more {
                    let count = page.row_count.to_string();
                    let said = say_with(
                        studio::GRID_FK_PREVIEW_MANY_ROWS_STATUS,
                        &[("count", Arg::from(count.as_str()))],
                        cx,
                    );
                    let chip = badge("fk-preview-more").variant(BadgeVariant::Info);
                    head = head.end(chip.label(said));
                }
                self.preview_rows(page, &preview.target.columns, cx)
            }
        };
        let close = cx.entity();
        let popover = point_popover("fk-preview", preview.at)
            .flush(true)
            .width(Width::W80.px().into())
            .on_close(move |_, cx| close.update(cx, |view, cx| view.close_preview(cx)))
            .child(head)
            .child(toolbar().kind(ToolbarKind::Popover).child(open))
            .child(body);
        Some(popover.into_any_element())
    }

    /// The first row of `page`, a line per column, masked as the grid draws it.
    fn preview_rows(&self, page: &TabularPage, targets: &[String], cx: &App) -> AnyElement {
        let masks = self.privacy.masks.as_ref();
        let rows = page
            .columns
            .iter()
            .zip(&page.chunks)
            .map(|(column, chunk)| {
                let keys = [
                    (
                        column.is_primary_key,
                        Tone::Warn,
                        studio::DEFINITION_PRIMARY_KEY_LABEL,
                    ),
                    (
                        targets.contains(&column.name),
                        Tone::Info,
                        studio::DEFINITION_FOREIGN_KEY_LABEL,
                    ),
                ];
                let mut name = row(Space::S2).child(text(column.name.clone()));
                let mut said = vec![(SharedString::from(column.name.clone()), px(0.0))];
                for (_, tone, label) in keys.into_iter().filter(|(on, ..)| *on) {
                    let label = say(label, cx);
                    said.push((label.clone(), Space::S2.px()));
                    name = name.child(note(tone, label));
                }
                let name = said.into_iter().fold(
                    Cell::element(name)
                        .medium()
                        .ink(column_kind(column.type_class).ink()),
                    |cell, (word, gap)| cell.measured(word, gap),
                );
                let value = if chunk.is_null(0) {
                    let null = badge("fk-preview-null").variant(BadgeVariant::Info);
                    Cell::element(null.label(say(studio::COMMON_NULL_VALUE_LABEL, cx)))
                } else {
                    let raw = chunk.text(0).into_owned();
                    let shown = masks
                        .and_then(|m| m.apply(&column.name, &raw))
                        .unwrap_or(raw);
                    let drawn = kira_grid::drawn(&shown);
                    if chunk.is_truncated(0) {
                        let id =
                            SharedString::from(format!("fk-preview-truncated-{}", column.name));
                        let cut = badge(id)
                            .variant(BadgeVariant::Warn)
                            .label(say(studio::COMMON_TRUNCATED_STATUS, cx));
                        let line = div().min_w_0().truncated(Truncate::End).child(text(drawn));
                        Cell::element(row(Space::S2).min_w_0().child(line).child(cut))
                    } else {
                        Cell::text(drawn)
                    }
                };
                table_row([name, value])
            });
        let columns = [
            table_column("").width(ColumnWidth::Content),
            table_column("").wrap(),
        ];
        let rows = table("fk-preview-table", columns)
            .headless()
            .dividers()
            .density(density(cx))
            .rows(rows);
        let body = column(Space::S0)
            .id("fk-preview-rows")
            .max_h(px(RECORD_PREVIEW_H))
            .overflow_y_scroll()
            .child(rows);
        body.thumbs().into_any_element()
    }
}

fn target_item(
    mut entry: Entry,
    target: Option<Target>,
    edit: bool,
    handle: AnyWindowHandle,
    cx: &mut Context<DataView>,
) -> MenuItem {
    entry.disabled = target.is_none();
    let view = cx.entity().downgrade();
    MenuItem::item(entry, move |cx| {
        let Some(target) = target.clone() else {
            return;
        };
        run_later(view.clone(), handle, cx, move |view, _, cx| {
            view.open_target(&target, edit, cx);
        });
    })
}

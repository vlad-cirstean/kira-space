//! The head, the data and filter toolbars, the columns popover, sorting and column order.

use std::rc::Rc;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, KeyDownEvent, ParentElement as _,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::view::hue::{band, hue};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::page::Strategy;
use kira_studio::view_op::{Move, Status};
use kira_studio::{Connections, path};
use kira_ui::controls::{BadgeVariant, ButtonVariant, Tone, action_button, badge, status_dot};
use kira_ui::forms::{SuggestField, ToggleItem, toggle_group};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::model::{SortSpec, SortTerm};
use serde_json::json;

use super::{DataView, PAGE_SIZES, shown_sort};
use crate::find;
use crate::grid::suggest::{Field, QuerySource};
use crate::view::{counted, say, say_with};

pub(crate) struct Filters {
    pub(crate) filter: Entity<InputState>,
    pub(crate) order_by: Entity<InputState>,
    pub(crate) search: Entity<InputState>,
    pub(super) where_box: Entity<SuggestField>,
    pub(super) order_box: Entity<SuggestField>,
}

/// The ORDER BY box shows typed text, never the sort the headers picked.
fn order_text(sort: Option<&SortSpec>) -> String {
    sort.filter(|s| s.kind == "text")
        .and_then(|s| s.text.clone())
        .unwrap_or_default()
}

impl Filters {
    pub(crate) fn new(
        filter: Option<&str>,
        sort: Option<&SortSpec>,
        window: &mut Window,
        cx: &mut Context<DataView>,
    ) -> Self {
        let mut input = |value: String, placeholder: &'static str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let filter = input(filter.unwrap_or_default().to_owned(), "WHERE");
        let order_by = input(order_text(sort), "ORDER BY");
        let search = input(String::new(), "");
        let view = cx.entity().downgrade();
        let mut query_box = |id: &'static str, field: Field, input: &Entity<InputState>| {
            let source = Rc::new(QuerySource {
                view: view.clone(),
                field,
            });
            cx.new(|cx| SuggestField::new(id, input, source, window, cx))
        };
        Self {
            where_box: query_box("filter-where-input", Field::Where, &filter),
            order_box: query_box("filter-orderby-input", Field::OrderBy, &order_by),
            filter,
            order_by,
            search,
        }
    }

    pub(crate) fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<DataView>,
    ) -> Vec<Subscription> {
        let mut list = Vec::new();
        for input in [&self.filter, &self.order_by] {
            list.push(
                cx.subscribe_in(input, window, move |view, _, event, window, cx| {
                    let applies = match event {
                        InputEvent::PressEnter { .. } => true,
                        // Switching tabs takes the box away; the draft waits there, unapplied.
                        InputEvent::Blur => view.on_screen(cx),
                        _ => false,
                    };
                    if applies {
                        view.apply_query(window, cx);
                    }
                }),
            );
        }
        list.push(cx.subscribe(&self.search, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        list
    }
}

fn term(column: &str, direction: &str) -> SortTerm {
    SortTerm {
        column: column.to_owned(),
        direction: direction.to_owned(),
    }
}

pub(crate) fn sort_by(terms: Vec<SortTerm>) -> Option<SortSpec> {
    (!terms.is_empty()).then(|| SortSpec {
        kind: "structured".to_owned(),
        terms,
        text: None,
    })
}

impl DataView {
    pub(super) fn on_screen(&self, cx: &gpui::App) -> bool {
        self.tabs
            .read(cx)
            .tab(&self.tab_id)
            .is_some_and(|t| t.active)
    }

    fn apply_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = |input: &Entity<InputState>, cx: &gpui::App| {
            let value = input.read(cx).value().trim().to_owned();
            (!value.is_empty()).then_some(value)
        };
        let filter = typed(&self.filters.filter, cx);
        let text = typed(&self.filters.order_by, cx);
        let sort = match text {
            Some(text) => Some(SortSpec {
                kind: "text".to_owned(),
                terms: Vec::new(),
                text: Some(text),
            }),
            None => self.sort.clone().filter(|s| s.kind != "text"),
        };
        if filter != self.filter || sort != self.sort {
            self.set_query(filter, sort, window, cx);
            self.record_history(cx);
        }
    }

    /// Puts the applied query back into the boxes.
    pub(super) fn revert_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filter = self.filter.clone().unwrap_or_default();
        let order = order_text(self.sort.as_ref());
        self.filters
            .filter
            .update(cx, |input, cx| input.set_value(filter, window, cx));
        self.filters
            .order_by
            .update(cx, |input, cx| input.set_value(order, window, cx));
    }

    pub(super) fn set_sort(
        &mut self,
        sort: Option<SortSpec>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filter = self.filter.clone();
        self.set_query(filter, sort, window, cx);
        self.revert_query(window, cx);
    }

    /// A header press: ascending, descending, none. `additive` keeps the other columns.
    pub(super) fn cycle_sort(
        &mut self,
        column: usize,
        additive: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.column_name(column) else {
            return;
        };
        // A typed ORDER BY counts as far as it names columns.
        let shown = match &self.rows {
            Some(rows) => shown_sort(self.sort.as_ref(), rows.page()),
            None => self.sort.clone(),
        };
        let mut terms = shown.map_or_else(Vec::new, |s| s.terms);
        let next = match terms.iter().find(|t| t.column == name) {
            None => Some("asc"),
            Some(t) if t.direction == "asc" => Some("desc"),
            Some(_) => None,
        };
        if !additive {
            terms.retain(|t| t.column == name);
        }
        let at = terms.iter().position(|t| t.column == name);
        match (at, next) {
            (Some(at), Some(direction)) => terms[at] = term(&name, direction),
            (Some(at), None) => {
                terms.remove(at);
            }
            (None, Some(direction)) => terms.push(term(&name, direction)),
            (None, None) => {}
        }
        self.set_sort(sort_by(terms), window, cx);
    }

    /// Moves the column at display position `from` to `to`.
    pub(super) fn reorder(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone() else {
            return;
        };
        let mut names: Vec<String> = self
            .order()
            .iter()
            .map(|&c| rows.page().columns[c].name.clone())
            .collect();
        if from >= names.len() || to >= names.len() {
            return;
        }
        let moved = names.remove(from);
        names.insert(to, moved);
        self.end_editing_before_redraw(cx);
        self.column_order = names;
        self.save(json!({ "columnOrder": self.column_order }), cx);
        self.redraw(false, cx);
    }

    /// The find and refresh keys, and Escape in the filter boxes.
    pub(super) fn view_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            self.revert_query(window, cx);
        }
    }

    pub(super) fn head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut head = div().flex().items_center().gap_2().px_2().h(px(28.0));
        let all = Connections::shared(cx);
        let record = all.read(cx).record(&self.connection_id);
        let connection = record.map(|r| r.name.clone());
        // The connection colour bands the head and tints its icon.
        let tinted = record.and_then(|r| {
            let (rest, _) = band(&r.color)?;
            Some((r.color.clone(), hue(&r.color)?, rest))
        });
        if let Some((name, colour, rest)) = &tinted {
            let glyph = div()
                .flex_none()
                .text_color(colour.hsla())
                .child(icon("table"));
            head = head
                .bg(rest.hsla())
                .child(mark(format!("hue-icon-{name}"), glyph));
        }
        let parts: Vec<String> = connection
            .into_iter()
            .chain(path::parents(&self.path))
            .collect();
        if !parts.is_empty() {
            head = head.child(text(format!("{} / ", parts.join(" / "))));
        }
        let target = path::tail(&self.path);
        if let Some((kind, name)) = target {
            head = head
                .child(mark("grid-target", div().child(text(name.to_owned()))))
                .child(badge("grid-kind-badge").label(kind.to_owned()));
        }
        if let Some(rows) = &self.rows {
            let columns = rows.page().columns.len() as i64;
            let columns = counted(studio::GRID_COLUMN_COUNT_STATUS, columns, cx);
            head = head.child(badge("grid-column-count-badge").label(columns));
            let writable = self.writable(cx) && rows.has_primary_key();
            let label = if writable {
                say(studio::GRID_WRITABLE_STATUS, cx)
            } else {
                say(common::STATE_READ_ONLY_STATUS, cx)
            };
            head = head.child(badge("grid-writable-badge").label(label));
        }
        if let Some(count) = &self.state.count {
            let rows = counted(studio::GRID_ROW_COUNT_STATUS, count.value as i64, cx);
            head = head.child(badge("grid-row-count-badge").label(rows));
        }
        let keys = self.meta.as_ref().map(|m| m.primary_key.join(", "));
        if let Some(names) = keys.filter(|k| !k.is_empty()) {
            let args = [("names", Arg::from(names.as_str()))];
            let label = say_with(studio::GRID_PRIMARY_KEY_STATUS, &args, cx);
            let chip = badge("grid-pk-chip")
                .label(label)
                .variant(BadgeVariant::Info);
            head = head.child(chip);
        }
        let hue = tinted.map_or_else(String::new, |(name, ..)| name);
        mark("view-head", head).data("hue", hue).into_any_element()
    }

    pub(super) fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let button = |id: &'static str, icon: &'static str, label: gpui::SharedString| {
            action_button(id)
                .icon(icon)
                .variant(ButtonVariant::Toolbar)
                .tooltip(tooltip_card(label))
        };
        let press = |f: fn(&mut DataView, &mut Window, &mut Context<DataView>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |view, cx| f(view, window, cx));
            }
        };
        let loading = self.state.status == Status::Loading;
        let has_page = self.rows.is_some();
        let page = self.page_index;
        let size = self.page_size;
        let last = self.state.last(size);
        let columns_tip = match &self.meta {
            Some(meta) => {
                let total = meta.columns.len();
                let shown = self.projection.as_ref().map_or(total, Vec::len);
                let args = [
                    ("shown", Arg::from(shown as i64)),
                    ("total", Arg::from(total as i64)),
                ];
                say_with(studio::GRID_COLUMNS_SHOWN_TOOLTIP, &args, cx).into()
            }
            None => say(studio::COMMON_COLUMNS_LABEL, cx),
        };
        let strategy =
            self.rows
                .as_ref()
                .map_or("offset", |rows| match rows.page().position.strategy {
                    Strategy::Keyset => "keyset",
                    Strategy::Offset => "offset",
                    Strategy::Cursor => "cursor",
                    Strategy::OffsetWindow => "offsetWindow",
                    Strategy::Batch => "batch",
                });
        let pager = div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                button(
                    "pager-first",
                    "chevron-left",
                    say(studio::PAGER_FIRST_PAGE_LABEL, cx),
                )
                .disabled(!has_page || page == 0)
                .on_press(press(|view, window, cx| {
                    view.go(Some(Move::to(0, view.page_size)), window, cx);
                })),
            )
            .child(
                button(
                    "pager-prev",
                    "arrow-left",
                    say(common::ACTION_PREVIOUS_PAGE_LABEL, cx),
                )
                .disabled(!has_page || page == 0)
                .on_press(press(|view, window, cx| {
                    let to = view.state.previous(view.page_index, view.page_size);
                    view.go(to, window, cx);
                })),
            )
            .child(
                mark(
                    "pager-page-input",
                    div().w(px(56.0)).child(Input::new(&self.jump)),
                )
                .text_input(self.jump.read(cx).value()),
            )
            .child(text(self.of_total(cx)))
            .child(
                button(
                    "pager-next",
                    "arrow-right",
                    say(common::ACTION_NEXT_PAGE_LABEL, cx),
                )
                .disabled(!self.state.has_more)
                .on_press(press(|view, window, cx| {
                    let to = view.state.next(view.page_index, view.page_size);
                    view.go(to, window, cx);
                })),
            )
            .child(
                button(
                    "pager-last",
                    "chevron-right",
                    say(studio::PAGER_LAST_PAGE_LABEL, cx),
                )
                .disabled(last.is_none())
                .on_press(press(|view, window, cx| {
                    let to = view.state.last(view.page_size);
                    view.go(to, window, cx);
                })),
            );
        let mut bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_2()
            .h(px(32.0));
        bar = bar
            .child(
                button(
                    "toolbar-refresh",
                    "refresh",
                    say(common::ACTION_REFRESH_LABEL, cx),
                )
                .tooltip(
                    tooltip_card(say(common::ACTION_REFRESH_LABEL, cx))
                        .shortcut(chord(ShortcutId::ViewRefresh, cx)),
                )
                .disabled(loading)
                .on_press(press(|view, _, cx| view.refresh(cx))),
            )
            .child(
                button(
                    "toolbar-stop",
                    "debug-stop",
                    say(common::ACTION_STOP_LABEL, cx),
                )
                .disabled(!loading)
                .on_press(press(|view, _, cx| view.stop(cx))),
            )
            .child(separator())
            .child(mark("pager", pager).data("pagination", strategy))
            .child(self.page_sizes(size, cx))
            .child(
                button("toolbar-count", "symbol-number", self.count_tooltip(cx))
                    .pending(self.counting.is_some())
                    .on_press(press(|view, _, cx| view.count(cx))),
            )
            .child(
                button("toolbar-columns", "list-selection", columns_tip.clone())
                    .tooltip(
                        tooltip_card(columns_tip)
                            .shortcut(chord(ShortcutId::DataFilterColumns, cx)),
                    )
                    .disabled(!has_page)
                    .content(div().children(
                        (self.projection.is_some() || !self.column_order.is_empty()).then(|| {
                            status_dot(Tone::Info, false, None).data("slot", "status-dot")
                        }),
                    ))
                    .on_press(press(|view, window, cx| {
                        view.open_columns(window.mouse_position(), window, cx);
                    })),
            );
        bar = bar.child(
            button(
                "toolbar-search",
                "search",
                say(common::ACTION_SEARCH_LABEL, cx),
            )
            .tooltip(
                tooltip_card(say(common::ACTION_SEARCH_LABEL, cx))
                    .shortcut(chord(ShortcutId::ViewFind, cx)),
            )
            .disabled(!has_page)
            .pressed(self.find.open)
            .on_press(press(find::open)),
        );
        if self.privacy.has_rules() {
            let tooltip = if !self.pending.is_empty() {
                studio::GRID_MASK_PREVIEW_PENDING_FIRST_TOOLTIP
            } else if self.privacy.on() {
                studio::GRID_MASK_PREVIEW_OFF_TOOLTIP
            } else {
                studio::GRID_MASK_PREVIEW_ON_TOOLTIP
            };
            bar = bar.child(
                button("toolbar-mask-preview", "eye-closed", say(tooltip, cx))
                    .disabled(!self.pending.is_empty() && !self.privacy.on())
                    .pressed(self.privacy.on())
                    .on_press(press(|view, _, cx| view.toggle_mask_preview(cx))),
            );
        }
        let writable = self.writable(cx);
        let marked = self.selected_rows(cx);
        bar = bar
            .child(
                button(
                    "toolbar-add-row",
                    "add",
                    say(studio::GRID_ADD_ROW_LABEL, cx),
                )
                .disabled(!(writable && has_page) || self.edit.committing)
                .on_press(press(|view, _, cx| view.add_row(cx))),
            )
            .child(
                button(
                    "toolbar-delete-row",
                    "trash",
                    self.delete_tooltip(&marked, cx),
                )
                .tooltip(
                    tooltip_card(self.delete_tooltip(&marked, cx))
                        .shortcut(chord(ShortcutId::GridDeleteRows, cx)),
                )
                .disabled(!self.can_delete(cx) || marked.is_empty())
                .on_press(press(|view, _, cx| {
                    let marked = view.selected_rows(cx);
                    view.delete_rows(&marked, cx);
                })),
            );
        if !self.pending.is_empty() {
            let count = self.pending.len() as i64;
            let label = counted(studio::GRID_PENDING_ROWS_STATUS, count, cx);
            bar = bar.child(
                badge("pending-count-chip")
                    .label(label)
                    .variant(BadgeVariant::Warn),
            );
            let off = self
                .rows
                .as_ref()
                .map_or(0, |rows| self.pending.off_page(rows));
            if off > 0 {
                let label = counted(studio::GRID_PENDING_OFF_PAGE_STATUS, off as i64, cx);
                bar = bar.child(badge("pending-off-page").label(label));
            }
            let committing = self.edit.committing;
            let stale = self.stale(cx);
            let can_write = self.connection_writable(cx);
            let gate = |label, cx: &mut Context<Self>| {
                if stale {
                    say(studio::COMMON_CONNECTION_LOST_TOOLTIP, cx)
                } else if !can_write {
                    say(studio::COMMON_CONNECTION_READ_ONLY_TOOLTIP, cx)
                } else {
                    say(label, cx)
                }
            };
            let preview_tip = gate(studio::GRID_PREVIEW_COMMAND_LABEL, cx);
            let commit_tip = gate(studio::GRID_COMMIT_PENDING_LABEL, cx);
            bar = bar
                .child(
                    button("toolbar-preview-command", "eye", preview_tip)
                        .disabled(!can_write || committing || stale)
                        .on_press(press(|view, window, cx| view.toggle_preview(window, cx))),
                )
                .child(
                    button(
                        "toolbar-discard-changes",
                        "discard",
                        say(studio::GRID_DISCARD_PENDING_LABEL, cx),
                    )
                    .disabled(committing || (!can_write && !stale))
                    .on_press(press(|view, window, cx| view.discard(window, cx))),
                )
                .child(
                    button("toolbar-commit-changes", "save", commit_tip)
                        .pending(committing)
                        .disabled(!can_write || committing || stale)
                        .on_press(press(|view, window, cx| view.commit(window, cx))),
                );
        }
        bar = bar.child(self.run_state(cx));
        let mut wrap = div().child(mark("data-toolbar", bar));
        wrap = wrap.children(self.columns_menu(cx));
        if let Some(preview) = self.preview_panel(cx) {
            wrap = wrap.child(preview);
        }
        wrap.into_any_element()
    }

    /// The pages the last count gives, after the page number.
    fn of_total(&self, cx: &mut Context<Self>) -> gpui::SharedString {
        let total = self.state.last(self.page_size).map(|to| to.page_index + 1);
        let total = total.map_or_else(|| Arg::from("?"), Arg::from);
        let args = [("value", Arg::from("")), ("total", total)];
        say_with(common::OF_TOTAL_LABEL, &args, cx)
            .trim()
            .to_owned()
            .into()
    }

    /// A failed refresh keeps the old count; a failed first count has none to keep.
    fn count_tooltip(&self, cx: &mut Context<Self>) -> gpui::SharedString {
        let error = self.state.count_error.as_deref();
        let Some(count) = self.state.count else {
            return match error {
                Some(error) => say_with(
                    studio::COMMON_COUNT_FAILED_TOOLTIP,
                    &[("error", Arg::from(error))],
                    cx,
                )
                .into(),
                None => say(studio::GRID_COUNT_TOOLTIP, cx),
            };
        };
        let total = if count.exact {
            studio::GRID_COUNT_EXACT_TOOLTIP
        } else {
            studio::GRID_COUNT_APPROX_TOOLTIP
        };
        let mut parts = vec![counted(total, count.value as i64, cx).to_string()];
        if count.stale {
            parts.push(say(studio::GRID_COUNT_STALE_TOOLTIP, cx).to_string());
        }
        if let Some(error) = error {
            let args = [("error", Arg::from(error))];
            parts.push(say_with(
                studio::GRID_COUNT_REFRESH_FAILED_TOOLTIP,
                &args,
                cx,
            ));
        }
        parts.join(". ").into()
    }

    fn delete_tooltip(&mut self, marked: &[usize], cx: &mut Context<Self>) -> gpui::SharedString {
        if !self.writable(cx) {
            say(studio::COMMON_CONNECTION_READ_ONLY_TOOLTIP, cx)
        } else if !self.has_cap("canDelete", cx) {
            say(studio::GRID_DELETE_UNSUPPORTED_TOOLTIP, cx)
        } else if !self.rows.as_ref().is_some_and(|r| r.has_primary_key()) {
            say(studio::GRID_NO_PRIMARY_KEY_TOOLTIP, cx)
        } else if marked.is_empty() {
            say(studio::GRID_SELECT_ROWS_FIRST_TOOLTIP, cx)
        } else {
            let count = [("count", Arg::from(marked.len() as i64))];
            say_with(studio::GRID_DELETE_ROWS_LABEL, &count, cx).into()
        }
    }

    /// The rows of the selection, for actions on whole rows.
    pub(super) fn selected_rows(&self, cx: &gpui::App) -> Vec<usize> {
        let grid = self.grid.read(cx);
        let count = grid.source().row_count();
        let rows = grid.selection().rows(count).into_iter();
        rows.map(|r| self.data_row(r)).collect()
    }

    fn page_sizes(&self, size: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let items = PAGE_SIZES
            .iter()
            .map(|&size| ToggleItem {
                value: size.to_string().into(),
                label: match size / 1000 {
                    0 => size.to_string(),
                    thousands => format!("{thousands}k"),
                }
                .into(),
                icon: None,
            })
            .collect();
        let group = toggle_group("page-size", items, vec![size.to_string().into()]).on_change(
            move |chosen, window, cx| {
                // Pressing the current size clears a toggle group; a page always has a size.
                if let Some(size) = chosen.first().and_then(|v| v.parse().ok()) {
                    view.update(cx, |view, cx| view.set_page_size(size, window, cx));
                }
            },
        );
        mark("page-size-picker", div().child(group))
    }

    pub(super) fn filter_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let label = say(common::ACTION_CLEAR_LABEL, cx);
        let clear = action_button("filter-clear")
            .label(label)
            .variant(ButtonVariant::Toolbar)
            .disabled(self.filter.is_none() && self.sort.is_none())
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| {
                    view.set_query(None, None, window, cx);
                    view.revert_query(window, cx);
                });
            });
        let open = cx.entity();
        let history = action_button("filter-history-button")
            .icon("history")
            .variant(ButtonVariant::Toolbar)
            .on_press(move |window, cx| {
                open.update(cx, |view, cx| {
                    view.open_history(window.mouse_position(), cx)
                });
            });
        let bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(32.0))
            .child(history)
            .child(div().flex_1().child(self.filters.where_box.clone()))
            .child(div().flex_1().child(self.filters.order_box.clone()))
            .child(clear);
        let popover = self.history_popover(cx);
        let toolbar = mark("filter-toolbar", bar);
        div().child(toolbar).children(popover).into_any_element()
    }

    pub(super) fn end_editing_before_redraw(&mut self, cx: &mut Context<Self>) {
        self.edit.clear(&self.grid, cx);
    }
}

fn separator() -> impl IntoElement {
    mark(
        "toolbar-separator",
        div()
            .flex_none()
            .w(px(1.0))
            .h(px(14.0))
            .bg(colours::BORDER.hsla()),
    )
}

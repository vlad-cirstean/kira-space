//! The columns popover: a draft of shown columns and their order, applied when it closes.

use kira_ui::Space;
use kira_ui::row;
use kira_ui::style::KiraStyle as _;
use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_core::behaviour::reorder::move_block;
use kira_core::shortcuts::{Scope, Shortcut, ShortcutId};
use kira_core::view::choice::view_checkbox;
use kira_grid::{Pos, Selection};
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::forms::search_field;
use kira_ui::overlay::{DelayedTooltip as _, Draft as Dismissal, point_popover, tooltip_card};
use kira_ui::{mark, text};
use serde_json::json;

use super::DataView;
use crate::view::say;

pub(crate) struct Draft {
    at: Point<Pixels>,
    shown: HashSet<String>,
    order: Vec<String>,
}

/// The column name under a drag, drawn at the pointer.
#[derive(Clone)]
struct Dragged(SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.0.clone())
    }
}

/// Names matching any term of `query`, split on spaces and commas; all when blank.
fn matches(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    let query = query.to_lowercase();
    let mut terms = query
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .peekable();
    terms.peek().is_none() || terms.any(|t| name.contains(t))
}

impl DataView {
    /// Every column the object has, the loaded page's when its description is not in.
    pub(super) fn all_columns(&self) -> Vec<String> {
        match (&self.meta, &self.rows) {
            (Some(meta), _) => meta.columns.iter().map(|c| c.name.clone()).collect(),
            (None, Some(rows)) => rows.page().columns.iter().map(|c| c.name.clone()).collect(),
            (None, None) => Vec::new(),
        }
    }

    /// A primary key column is always shown: a row is identified by it.
    fn is_key(&self, name: &str) -> bool {
        self.meta
            .as_ref()
            .is_some_and(|m| m.primary_key.iter().any(|k| k == name))
    }

    /// The projection that shows exactly `shown`; none or all shown means no projection.
    fn projection_of(&self, shown: &HashSet<String>) -> Option<Vec<String>> {
        let all = self.all_columns();
        let next: Vec<String> = all.iter().filter(|c| shown.contains(*c)).cloned().collect();
        (!next.is_empty() && next.len() < all.len()).then_some(next)
    }

    pub(super) fn hide_column(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self
            .projection
            .clone()
            .unwrap_or_else(|| self.all_columns());
        let shown = current.into_iter().filter(|c| c != name).collect();
        let next = self.projection_of(&shown);
        self.set_projection(next, window, cx);
    }

    pub(super) fn open_columns(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let all = self.all_columns();
        let shown = self.projection.clone().unwrap_or_else(|| all.clone());
        let mut order: Vec<String> = self
            .column_order
            .iter()
            .filter(|n| all.contains(n))
            .cloned()
            .collect();
        order.extend(all.into_iter().filter(|n| !self.column_order.contains(n)));
        self.columns = Some(Draft {
            at,
            shown: shown.into_iter().collect(),
            order,
        });
        // The popover takes the focus on its first frame, so the box asks after it.
        let search = self.filters.search.clone();
        search.update(cx, |input, cx| input.set_value("", window, cx));
        window.on_next_frame(move |window, cx| {
            search.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.notify();
    }

    fn close_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.columns.take() else {
            return;
        };
        cx.notify();
        let natural = self.all_columns();
        if natural.is_empty() {
            return;
        }
        let order = if draft.order == natural {
            Vec::new()
        } else {
            draft.order
        };
        if order != self.column_order {
            self.edit.clear(&self.grid, cx);
            self.column_order = order;
            self.save(json!({ "columnOrder": self.column_order }), cx);
            self.redraw(false, cx);
        }
        let projection = self.projection_of(&draft.shown);
        if projection != self.projection {
            self.set_projection(projection, window, cx);
        }
    }

    fn reveal_column(&mut self, name: &str, cx: &mut Context<Self>) {
        let column =
            (0..self.order().len()).find(|&at| self.column_name(at).as_deref() == Some(name));
        let Some(column) = column else {
            return;
        };
        let row = self.grid.read(cx).first_visible();
        let at = Pos { row, column };
        self.grid.update(cx, |grid, cx| {
            grid.select(Selection::cell(at), cx);
            grid.show_cell(at, cx);
        });
    }

    /// Alt+Up and Alt+Down: `name` trades places with the next listed column.
    fn step_column(&mut self, name: &str, down: bool, cx: &mut Context<Self>) {
        let query = self.filters.search.read(cx).value().to_string();
        let Some(draft) = &mut self.columns else {
            return;
        };
        let listed: Vec<&String> = draft.order.iter().filter(|n| matches(n, &query)).collect();
        let Some(at) = listed.iter().position(|n| *n == name) else {
            return;
        };
        let next = if down {
            listed.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|at| listed.get(at))
        };
        let Some(onto) = next.map(|n| (*n).clone()) else {
            return;
        };
        draft.order = move_block(&draft.order, &[name.to_owned()], &onto);
        cx.notify();
    }

    fn column_row(&self, name: &str, shown: bool, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let (reveal, moved) = (view.clone(), view.clone());
        let stepped = (view, name.to_owned());
        let owned = name.to_owned();
        let key = self.is_key(name);
        let checkbox = view_checkbox(
            "columns-menu-item",
            owned.clone(),
            shown,
            cx,
            move |view: &mut Self, checked, _, cx| {
                if let Some(draft) = &mut view.columns {
                    if checked {
                        draft.shown.insert(owned.clone());
                    } else {
                        draft.shown.remove(&owned);
                    }
                    cx.notify();
                }
            },
        )
        .disabled(key);
        // A disabled box takes no hover of its own, so its wrapper carries the tip.
        let checkbox = div()
            .id(SharedString::from(format!("column-check-{name}")))
            .when(key, |el| {
                let tip = say(studio::GRID_COLUMNS_PRIMARY_KEY_TOOLTIP, cx);
                el.delayed_tooltip(kira_ui::overlay::tooltip(tip, None))
            })
            .child(checkbox);
        // Display only: a hidden column has no cells to scroll to.
        let rendered =
            (0..self.order().len()).any(|at| self.column_name(at).as_deref() == Some(name));
        let tip = if rendered {
            studio::GRID_COLUMNS_REVEAL_TOOLTIP
        } else {
            studio::GRID_COLUMNS_REVEAL_HIDDEN_TOOLTIP
        };
        let tip = say(tip, cx);
        let target = name.to_owned();
        let eye = action_button("columns-menu-reveal")
            .icon("eye")
            .variant(ButtonVariant::Toolbar)
            .disabled(!rendered)
            .tooltip(tooltip_card(tip))
            .on_press(move |_, cx| {
                reveal.update(cx, |view, cx| view.reveal_column(&target, cx));
            });
        let onto = name.to_owned();
        let row = row(Space::S0)
            .id(SharedString::from(format!("column-{name}")))
            .key_context(Scope::List.key_context().unwrap_or_default())
            .on_action(move |chord: &Shortcut, _, cx| {
                let down = match chord.id {
                    ShortcutId::ListMoveUp => false,
                    ShortcutId::ListMoveDown => true,
                    _ => return cx.propagate(),
                };
                let (view, name) = &stepped;
                view.update(cx, |view, cx| view.step_column(name, down, cx));
            })
            .justify_between()
            .child(checkbox)
            .child(eye)
            .on_drag(Dragged(name.to_owned().into()), |dragged, _, _, cx| {
                cx.new(|_| dragged.clone())
            })
            .on_drop(move |dragged: &Dragged, _, cx| {
                moved.update(cx, |view, cx| {
                    if let Some(draft) = &mut view.columns {
                        let moving = [dragged.0.to_string()];
                        draft.order = move_block(&draft.order, &moving, &onto);
                        cx.notify();
                    }
                });
            });
        mark("columns-menu-row", row)
            .data("name", name.to_owned())
            .into_any_element()
    }

    pub(super) fn columns_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.columns.as_ref()?;
        let view = cx.entity();
        let (close, all, none) = (view.clone(), view.clone(), view);
        let mut popover = point_popover("columns-menu", draft.at)
            .draft(Dismissal::Commits)
            .toggle(self.columns_button.clone())
            .on_close(move |window, cx| {
                close.update(cx, |view, cx| view.close_columns(window, cx));
            });
        popover = popover.child(search_field(
            "columns-menu-search",
            &self.filters.search,
            say(studio::GRID_COLUMNS_SEARCH_ARIA, cx),
            say(common::ACTION_CLEAR_SEARCH_LABEL, cx),
        ));
        let bar = div()
            .flex()
            .gap_by(Space::S2)
            .child(
                action_button("columns-select-all")
                    .icon("check-all")
                    .label(say(common::STATE_ALL_OPTION, cx))
                    .variant(ButtonVariant::Toolbar)
                    .on_press(move |_, cx| {
                        all.update(cx, |view, cx| {
                            let every = view.all_columns();
                            if let Some(draft) = &mut view.columns {
                                draft.shown = every.into_iter().collect();
                                cx.notify();
                            }
                        });
                    }),
            )
            .child(
                action_button("columns-select-none")
                    .icon("clear-all")
                    .label(say(common::STATE_NONE_OPTION, cx))
                    .variant(ButtonVariant::Toolbar)
                    .on_press(move |_, cx| {
                        none.update(cx, |view, cx| {
                            let keys = view.meta.as_ref().map(|m| m.primary_key.clone());
                            if let Some(draft) = &mut view.columns {
                                draft.shown = keys.unwrap_or_default().into_iter().collect();
                                cx.notify();
                            }
                        });
                    }),
            );
        popover = popover.child(bar);
        let query = self.filters.search.read(cx).value().to_string();
        let mut any = false;
        for name in &draft.order {
            if matches(name, &query) {
                any = true;
                let shown = draft.shown.contains(name);
                popover = popover.child(self.column_row(name, shown, cx));
            }
        }
        if !any && !query.trim().is_empty() {
            let none = say(studio::GRID_COLUMNS_NO_MATCH_STATUS, cx);
            popover = popover.child(mark("columns-menu-no-match", div().child(text(none))));
        }
        let all = kira_studio::Connections::shared(cx);
        let projected = all.read(cx).has_cap(&self.connection_id, "projection");
        let hint = if projected {
            studio::GRID_COLUMNS_FOOTER_SERVER_HINT
        } else {
            studio::GRID_COLUMNS_FOOTER_CLIENT_HINT
        };
        popover = popover.child(mark(
            "columns-menu-footer",
            div().child(text(say(hint, cx))),
        ));
        Some(popover.into_any_element())
    }
}

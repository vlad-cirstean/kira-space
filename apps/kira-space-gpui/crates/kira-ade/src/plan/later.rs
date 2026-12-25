//! The Later page: the Later and Backlog shelves, reordered and swapped by dragging; Alt+Up and
//! Alt+Down move the focused row within its shelf.

use kira_ui::scale::{SHELF_AGO_W, SHELF_MARK_W, SHELF_MIN_H, Space};
use kira_ui::style::KiraStyle as _;
use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Bounds, Context, DragMoveEvent, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Pixels, Point, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_ade_state::board::shelf::Shelf;
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{ButtonSize, ButtonVariant, InlineKind, action_button, inline_state};
use kira_ui::scroll::ScrollThumbs as _;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::ShelveTaskArgs;
use kira_wire::bridge;

use super::PlanView;
use super::card::menu_on_right_click;
use super::drag::Dragged;
use super::model::{Card, PlanModel};

type Row = (String, Bounds<Pixels>);

/// Where each shelf and its rows were last painted.
#[derive(Default)]
struct Geometry {
    shelves: Vec<(Shelf, Bounds<Pixels>)>,
    later: Vec<Row>,
    backlog: Vec<Row>,
}

impl Geometry {
    fn rows(&mut self, shelf: Shelf) -> &mut Vec<Row> {
        match shelf {
            Shelf::Backlog => &mut self.backlog,
            _ => &mut self.later,
        }
    }

    /// The shelf under `at` and the task a release there lands before, empty for the end.
    fn target(&mut self, at: Point<Pixels>, dragged: &str) -> Option<(Shelf, String)> {
        let shelf = self.shelves.iter().find(|(_, b)| b.contains(&at))?.0;
        let before = self
            .rows(shelf)
            .iter()
            .find(|(id, bounds)| id != dragged && bounds.center().y > at.y)
            .map_or_else(String::new, |(id, _)| id.clone());
        Some((shelf, before))
    }
}

/// The task a row lands before when one place up or down, empty for the end; `None` at that end.
struct Steps {
    up: Option<String>,
    down: Option<String>,
}

impl Steps {
    fn of(ids: &[String], at: usize) -> Self {
        Self {
            up: at.checked_sub(1).map(|to| ids[to].clone()),
            down: (at + 1 < ids.len()).then(|| ids.get(at + 2).cloned().unwrap_or_default()),
        }
    }
}

#[derive(Default)]
pub(super) struct ShelfDrag {
    geometry: Rc<RefCell<Geometry>>,
    over: Option<(Shelf, String)>,
    write: AsyncAction,
}

impl PlanView {
    fn shelf_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let dragged = event.drag(cx).task_id.clone();
        let target = self
            .shelf_drag
            .geometry
            .borrow_mut()
            .target(event.event.position, &dragged);
        if self.shelf_drag.over != target {
            self.shelf_drag.over = target;
            cx.notify();
        }
    }

    fn shelf_drop(&mut self, dragged: &Dragged, cx: &mut Context<Self>) {
        let Some((shelf, before_id)) = self.shelf_drag.over.take() else {
            return;
        };
        self.shelve(dragged.task_id.clone(), shelf, before_id, cx);
    }

    fn shelve(&mut self, task_id: String, shelf: Shelf, before_id: String, cx: &mut Context<Self>) {
        let args = ShelveTaskArgs {
            task_id,
            shelf: shelf.name().to_string(),
            before_id,
        };
        if self.shelf_drag.write.pending() {
            let call = client::call(bridge::ADE_TASK_SERVICE_SHELVE_TASK, (args,), cx);
            self.beside(call, error_text, |_, _| {}, cx);
            cx.notify();
            return;
        }
        self.shelf_drag.write.run(
            cx,
            |this: &mut Self| &mut this.shelf_drag.write,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_SHELVE_TASK, (args,), cx);
                async move { call.await }
            },
            |_, _, _| {},
        );
        cx.notify();
    }

    /// No selection, or one that left the board, gives way to the top task.
    pub(super) fn select_planned(&mut self, model: &PlanModel, cx: &Context<Self>) {
        let held = self.board(cx).is_some_and(|board| {
            board
                .tasks
                .iter()
                .any(|task| Some(task.id.as_str()) == self.selected.as_deref())
        });
        let held = held || self.archived_id(cx).is_some();
        if !held && let Some(first) = model.bands.iter().flat_map(|band| &band.cards).next() {
            self.selected = Some(first.task_id.clone());
        }
    }

    /// A selection off the shelves gives way to the first shelf task.
    pub(super) fn select_shelved(&mut self, model: &PlanModel) {
        let all = || model.later.iter().chain(&model.backlog);
        if !all().any(|c| Some(c.task_id.as_str()) == self.selected.as_deref())
            && let Some(first) = all().next()
        {
            self.selected = Some(first.task_id.clone());
        }
    }

    fn shelf_row(
        &self,
        card: &Card,
        shelf: Shelf,
        steps: Steps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let selected = self.selected.as_deref() == Some(&task_id);
        let created = card.created;
        let ago = window.use_keyed_state(
            SharedString::from(format!("ade-shelf-ago-{task_id}")),
            cx,
            |_, cx| RelativeTime::new(created, cx),
        );
        let facts = [
            card.meta.clone(),
            card.repos.join(" · "),
            if card.notes {
                t(cx, space::COMMON_NOTES_LABEL, &[])
            } else {
                String::new()
            },
        ]
        .into_iter()
        .filter(|fact| !fact.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let more_view = cx.entity();
        let more_task = task_id.clone();
        let more = action_button("ade-shelf-more")
            .focus_key(format!("ade-shelf-more-{task_id}"))
            .icon("ellipsis")
            .name(t(cx, common::MORE_ACTIONS_TOOLTIP, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                more_view.update(cx, |this, cx| {
                    this.open_card_menu(&more_task, at, window, cx);
                });
            });
        let (select_task, menu_task) = (task_id.clone(), task_id.clone());
        let focus = window
            .use_keyed_state(
                SharedString::from(format!("ade-shelf-focus-{task_id}")),
                cx,
                |_, cx| cx.focus_handle().tab_stop(true),
            )
            .read(cx)
            .clone();
        let moved_task = task_id.clone();
        let dragged = Dragged {
            task_id: task_id.clone(),
            title: card.title.clone(),
        };
        let body = div()
            .id(SharedString::from(format!("ade-shelf-row-{task_id}")))
            .role(Role::Button)
            .track_focus(&focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                let mods = &key.modifiers;
                if !mods.alt || mods.shift || mods.control || mods.platform {
                    return;
                }
                let before = match key.key.as_str() {
                    "up" => &steps.up,
                    "down" => &steps.down,
                    _ => return,
                };
                cx.stop_propagation();
                if let Some(before) = before {
                    this.shelve(moved_task.clone(), shelf, before.clone(), cx);
                }
            }))
            .group(super::card::HEAD_GROUP)
            .flex()
            .flex_row()
            .items_center()
            .gap_by(Space::S4)
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .cursor_grab()
            .bg(if selected {
                card.hue.bands().1.hsla()
            } else {
                card.hue.bands().0.hsla()
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(select_task.clone());
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, menu_on_right_click(&menu_task, cx))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .child(mark(
                "ade-row-lead",
                div()
                    .flex_none()
                    .w(px(SHELF_MARK_W))
                    .child(self.sessions_indicator(card, cx)),
            ))
            .child(mark(
                "ade-shelf-title",
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .child(self.card_title(card, cx)),
            ))
            .when(!card.key.is_empty(), |row| {
                row.child(mark(
                    "ade-task-key",
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(card.key.clone())),
                ))
            })
            .child(self.estimate_chip(card, cx))
            .child(self.status_cell(card, cx))
            .when(!facts.is_empty(), |row| {
                row.child(mark(
                    "ade-shelf-facts",
                    div()
                        .truncate()
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(text(facts)),
                ))
            })
            .child(mark(
                "ade-shelf-ago",
                div().flex_none().w(px(SHELF_AGO_W)).child(ago),
            ))
            .child(more);
        let mut row = mark("ade-shelf-row", body)
            .focus(&focus)
            .data("task-id", task_id)
            .data("hue", card.hue.name());
        if selected {
            row = row.data("selected", "true");
        }
        row
    }

    fn shelf(
        &self,
        shelf: Shelf,
        cards: &[Card],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (testid, label, empty) = if shelf == Shelf::Backlog {
            (
                "ade-shelf-backlog",
                t(cx, space::COMMON_BACKLOG_LABEL, &[]),
                space::COMMON_BACKLOG_EMPTY_EMPTY,
            )
        } else {
            (
                "ade-shelf-later",
                t(cx, common::LATER_LABEL, &[]),
                space::ADE_LATER_LATER_EMPTY_EMPTY,
            )
        };
        let ids: Vec<String> = cards.iter().map(|c| c.task_id.clone()).collect();
        let geometry = self.shelf_drag.geometry.clone();
        let rows: Vec<AnyElement> = cards
            .iter()
            .enumerate()
            .map(|(at, card)| {
                let steps = Steps::of(&ids, at);
                self.shelf_row(card, shelf, steps, window, cx)
                    .into_any_element()
            })
            .collect();
        let list = div()
            .flex()
            .flex_col()
            .min_h(px(SHELF_MIN_H))
            .on_children_prepainted(move |bounds, _, _| {
                let painted = ids.iter().cloned().zip(bounds).collect();
                *geometry.borrow_mut().rows(shelf) = painted;
            })
            .children(rows)
            .when(cards.is_empty(), |list| {
                list.child(inline_state(InlineKind::Empty).child(text(t(cx, empty, &[]))))
            });
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .pad_x(Space::S4)
                    .pt(Space::S5.px())
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(label)),
            )
            .child(mark("ade-shelf-list", list));
        mark(testid, body)
    }

    pub(super) fn later_page(
        &self,
        model: &PlanModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let geometry = self.shelf_drag.geometry.clone();
        let error = self.shelf_drag.write.error().map(|error| {
            mark(
                "ade-later-error",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(error.to_string())),
            )
        });
        let shelves = [
            self.shelf(Shelf::Later, &model.later, window, cx)
                .into_any_element(),
            self.shelf(Shelf::Backlog, &model.backlog, window, cx)
                .into_any_element(),
        ];
        let lists = div()
            .flex()
            .flex_col()
            .on_children_prepainted(move |bounds, _, _| {
                geometry.borrow_mut().shelves = [Shelf::Later, Shelf::Backlog]
                    .into_iter()
                    .zip(bounds)
                    .collect();
            })
            .children(shelves);
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .on_drag_move(cx.listener(|this, event, _, cx| this.shelf_over(event, cx)))
            .on_drop(cx.listener(|this, dragged, _, cx| this.shelf_drop(dragged, cx)))
            .child(div().pad_x(Space::S5).pad_y(Space::S4).child(text(t(
                cx,
                common::LATER_LABEL,
                &[],
            ))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_by(Space::S4)
                    .pad_x(Space::S5)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(t(cx, space::ADE_LATER_INTRO_HINT, &[])))
                    .children(error),
            )
            .child(
                div()
                    .id("ade-later-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(Space::S5.px())
                    .child(lists)
                    .thumbs(),
            );
        mark("ade-later", body)
    }
}

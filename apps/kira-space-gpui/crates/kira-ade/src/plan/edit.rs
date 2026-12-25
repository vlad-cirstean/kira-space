//! Editing on a card: the title in place and the estimate in a popover.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, SharedString,
    Styled as _, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{InlineEdit, ToggleItem, form_input, toggle_group};
use kira_ui::overlay::point_popover;
use kira_ui::scale::{Space, Width};
use kira_ui::style::KiraStyle as _;
use kira_ui::style::revealed;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::{TaskPatch, UpdateTaskArgs};
use kira_wire::bridge;

use super::PlanView;
use super::model::Card;
use kira_core::behaviour::action::AsyncAction;

/// Where an estimate field sits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EstSlot {
    Popover,
    Panel,
}

pub(crate) struct Estimating {
    pub(crate) task_id: String,
    /// The board's value the field last followed.
    pub(crate) synced: String,
    at: Point<Pixels>,
    input: Entity<InputState>,
    /// `h` or `d`.
    unit: &'static str,
    /// The value last written.
    saved: String,
    days: i64,
    _subscription: Subscription,
}

/// A field over a task's stored estimate.
pub(crate) fn estimating(
    slot: EstSlot,
    task_id: String,
    est: &str,
    days: i64,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<PlanView>,
) -> Estimating {
    let (number, unit) = split(est);
    let input = cx.new(|cx| InputState::new(window, cx).default_value(number));
    let subscription = cx.subscribe(&input, move |this, _, event, cx| {
        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            this.commit_estimate(slot, cx);
        }
    });
    Estimating {
        task_id,
        synced: est.to_string(),
        at,
        input,
        unit,
        saved: est.to_string(),
        days,
        _subscription: subscription,
    }
}

impl Estimating {
    /// Follows a value the board changed.
    pub(crate) fn follow(&mut self, est: &str, days: i64, window: &mut Window, cx: &mut App) {
        self.days = days;
        if self.synced == est {
            return;
        }
        self.synced = est.to_string();
        self.saved = est.to_string();
        let (number, unit) = split(est);
        self.unit = unit;
        self.input
            .update(cx, |input, cx| input.set_value(number, window, cx));
    }
}

/// `Task.est` is `<n>h` or `<n>d`.
fn split(est: &str) -> (String, &'static str) {
    let est = est.trim();
    for unit in ["h", "d"] {
        if let Some(number) = est.strip_suffix(unit) {
            let number = number.trim_end();
            if number.parse::<f64>().is_ok() {
                return (number.to_string(), unit);
            }
        }
    }
    (String::new(), "h")
}

/// The write, with the board read again however it ends.
fn update_estimate(
    args: UpdateTaskArgs,
    cx: &mut Context<PlanView>,
) -> gpui::Task<Result<kira_wire::adewire::Task, CallError>> {
    let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx);
    cx.spawn(async move |_, cx| {
        let result = call.await;
        cx.update(|cx| client::invalidate(&Prefix::method(bridge::ADE_TASK_SERVICE_BOARD), cx));
        result
    })
}

impl PlanView {
    /// The field needs the window, which a menu item does not hand out: the next draw builds it.
    pub(super) fn begin_rename(&mut self, task_id: String, cx: &mut Context<Self>) {
        self.renaming = Some((task_id, None));
        cx.notify();
    }

    /// Builds the rename field asked for since the last draw.
    pub(super) fn ensure_rename_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((task_id, None)) = &self.renaming else {
            return;
        };
        let task_id = task_id.clone();
        let Some(title) = self.board(cx).and_then(|board| {
            let task = board.tasks.iter().find(|t| t.id == task_id)?;
            Some(task.title.clone())
        }) else {
            self.renaming = None;
            return;
        };
        let commit_view = cx.entity().downgrade();
        let cancel_view = commit_view.clone();
        let commit_task = task_id.clone();
        let label = t(cx, space::ADE_BOARD_NEW_TASK_LABEL, &[]);
        let field = cx.new(|cx| {
            InlineEdit::new(
                "ade-card-title-input",
                label,
                &title,
                move |value, _, cx| {
                    rename(
                        commit_view.clone(),
                        commit_task.clone(),
                        value.to_string(),
                        cx,
                    )
                },
                move |_, cx| {
                    cancel_view
                        .update(cx, |this, cx| {
                            this.renaming = None;
                            cx.notify();
                        })
                        .ok();
                },
                window,
                cx,
            )
        });
        field
            .clone()
            .update(cx, |field, cx| field.focus(window, cx));
        self.renaming = Some((task_id, Some(field)));
    }

    pub(super) fn estimate_chip(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let task_id = card.task_id.clone();
        let button = action_button("ade-card-est")
            .focus_key(format!("ade-card-est-{task_id}"))
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                view.update(cx, |this, cx| {
                    this.open_estimate(task_id.clone(), Some(at), window, cx);
                });
            });
        if card.estimate.is_empty() {
            let button = button
                .icon("watch")
                .name(t(cx, space::ADE_ESTIMATE_FIELD_LABEL, &[]));
            revealed(div(), super::card::HEAD_GROUP)
                .child(button)
                .into_any_element()
        } else {
            let name = t(
                cx,
                space::ADE_PLAN_CARD_ESTIMATE_ARIA,
                &[("value", Arg::Text(card.estimate.clone()))],
            );
            button
                .size(ButtonSize::Chip)
                .label(card.estimate.clone())
                .name(name)
                .into_any_element()
        }
    }

    /// `at` is `None` from the card menu, which leaves the pointer where it opened.
    pub(super) fn open_estimate(
        &mut self,
        task_id: String,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(board) = self.board(cx) else { return };
        let Some(task) = board.tasks.iter().find(|t| t.id == task_id) else {
            return;
        };
        self.estimate.reset();
        let days = self
            .model(cx)
            .and_then(|m| m.card(&task_id).map(|(_, c)| c.span))
            .unwrap_or_default();
        let at = at.unwrap_or(self.menu_at);
        let open = estimating(EstSlot::Popover, task_id, &task.est, days, at, window, cx);
        let focus = open.input.clone();
        window.defer(cx, move |window, cx| {
            focus.focus_handle(cx).focus(window, cx);
        });
        self.estimating = Some(open);
        cx.notify();
    }

    fn estimate_of(&mut self, slot: EstSlot) -> Option<&mut Estimating> {
        match slot {
            EstSlot::Popover => self.estimating.as_mut(),
            EstSlot::Panel => self.panel.estimate.as_mut(),
        }
    }

    fn estimate_action(&mut self, slot: EstSlot) -> &mut AsyncAction {
        match slot {
            EstSlot::Popover => &mut self.estimate,
            EstSlot::Panel => &mut self.panel.estimating,
        }
    }

    fn commit_estimate(&mut self, slot: EstSlot, cx: &mut Context<Self>) {
        let Some(open) = self.estimate_of(slot) else {
            return;
        };
        let number = open.input.read(cx).value().trim().to_string();
        let value = if number.is_empty() {
            String::new()
        } else {
            format!("{number}{}", open.unit)
        };
        self.write_estimate(slot, value, cx);
    }

    fn write_estimate(&mut self, slot: EstSlot, value: String, cx: &mut Context<Self>) {
        let Some(open) = self.estimate_of(slot) else {
            return;
        };
        if open.saved == value {
            return;
        }
        open.saved.clone_from(&value);
        let task_id = open.task_id.clone();
        self.show_estimate(&task_id, &value, cx);
        let args = UpdateTaskArgs {
            task_id,
            patch: TaskPatch {
                est: Some(value),
                ..TaskPatch::default()
            },
        };
        if self.estimate_action(slot).pending() {
            let call = update_estimate(args, cx);
            self.beside(call, error_text, |_, _| {}, cx);
            cx.notify();
            return;
        }
        self.estimate_action(slot).run(
            cx,
            move |this: &mut Self| this.estimate_action(slot),
            move |cx| update_estimate(args, cx),
            |_, _, _| {},
        );
        cx.notify();
    }

    /// The board shows the new estimate before the write answers; the read after it corrects it.
    fn show_estimate(&self, task_id: &str, value: &str, cx: &Context<Self>) {
        let Some(mut board) = self.board(cx).map(|board| (*board).clone()) else {
            return;
        };
        if let Some(task) = board.tasks.iter_mut().find(|t| t.id == task_id) {
            value.clone_into(&mut task.est);
            client::set_answer(bridge::ADE_TASK_SERVICE_BOARD, [(); 0], board, cx);
        }
    }

    /// The number, its unit, the clear button and the days it spans.
    pub(crate) fn estimate_line(
        &self,
        slot: EstSlot,
        open: &Estimating,
        cx: &mut Context<Self>,
    ) -> Div {
        let view = cx.entity();
        let unit_view = view.clone();
        let item = |value: &'static str, label: String| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        };
        let units = toggle_group(
            "ade-estimate-unit",
            vec![
                item("h", t(cx, space::ADE_ESTIMATE_HOURS_OPTION, &[])),
                item("d", t(cx, space::ADE_ESTIMATE_DAYS_OPTION, &[])),
            ],
            vec![SharedString::from(open.unit)],
        )
        .on_change(move |chosen, _, cx| {
            let Some(unit) = chosen.first() else { return };
            let unit = if unit == "d" { "d" } else { "h" };
            unit_view.update(cx, |this, cx| {
                if let Some(open) = this.estimate_of(slot) {
                    open.unit = unit;
                    if !open.input.read(cx).value().trim().is_empty() {
                        this.commit_estimate(slot, cx);
                    }
                    cx.notify();
                }
            });
        });
        let clear = (!open.saved.is_empty()).then(|| {
            let view = view.clone();
            action_button("ade-estimate-clear")
                .icon("close")
                .name(t(cx, space::ADE_ESTIMATE_CLEAR_TOOLTIP, &[]))
                .variant(ButtonVariant::Toolbar)
                .on_press(move |window, cx| {
                    view.update(cx, |this, cx| {
                        if let Some(open) = this.estimate_of(slot) {
                            open.input
                                .clone()
                                .update(cx, |input, cx| input.set_value("", window, cx));
                        }
                        this.write_estimate(slot, String::new(), cx);
                    });
                })
        });
        let hint = (open.days > 1).then(|| {
            t(
                cx,
                space::ADE_ESTIMATE_SPANS_LABEL,
                &[(
                    "count",
                    crate::text::count(open.days.unsigned_abs() as usize),
                )],
            )
        });
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_by(Space::S3)
            .child(
                div()
                    .wide(Width::W24)
                    .child(form_input("ade-estimate-num", &open.input)),
            )
            // A press on a unit must not blur the number first, which would save the old unit.
            .child(
                div()
                    .capture_any_mouse_down(|_, window, _| window.prevent_default())
                    .child(
                        mark("ade-estimate-units", div().child(units))
                            .data("slot", "secondary-tabs"),
                    ),
            )
            .children(clear)
            .when_some(hint, |line, hint| {
                line.child(
                    div()
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(text(hint)),
                )
            })
    }

    pub(crate) fn estimate_error(&self, slot: EstSlot) -> Option<impl IntoElement + use<>> {
        let action = match slot {
            EstSlot::Popover => &self.estimate,
            EstSlot::Panel => &self.panel.estimating,
        };
        action.error().map(|error| {
            mark(
                "ade-estimate-error",
                div()
                    .text_color(colours::ERROR.hsla())
                    .child(text(error.to_string())),
            )
        })
    }

    pub(super) fn estimate_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.estimating.as_ref()?;
        let line = self.estimate_line(EstSlot::Popover, open, cx);
        let error = self.estimate_error(EstSlot::Popover);
        let view = cx.entity();
        let body = div()
            .flex()
            .flex_col()
            .gap_by(Space::S1)
            .pad(Space::S4)
            .child(line)
            .children(error);
        Some(
            point_popover("ade-row-est-popover", open.at)
                .on_close(move |_, cx| {
                    view.update(cx, |this, cx| {
                        // A click outside keeps what was typed.
                        this.commit_estimate(EstSlot::Popover, cx);
                        this.estimating = None;
                        cx.notify();
                    });
                })
                .child(mark("ade-row-est", body))
                .into_any_element(),
        )
    }
}

fn rename(
    view: gpui::WeakEntity<PlanView>,
    task_id: String,
    title: String,
    cx: &mut App,
) -> gpui::Task<Result<(), SharedString>> {
    let args = UpdateTaskArgs {
        task_id,
        patch: TaskPatch {
            title: Some(title),
            ..TaskPatch::default()
        },
    };
    let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx);
    cx.spawn(async move |cx| {
        call.await
            .map_err(|error| SharedString::from(error_text(&error)))?;
        view.update(cx, |this, cx| {
            this.renaming = None;
            cx.notify();
        })
        .ok();
        Ok(())
    })
}

//! A task card: its head and its branch rows.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, point, px,
};
use kira_core::hosts::host_badge;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::DATA_FONT;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip;
use kira_ui::style::{KiraStyle as _, TextSize, hover_actions};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{mark, text};

use super::PlanView;
use super::drag::Dragged;
use super::family::{orchestrator_badge, parent_chip};
use super::fold::FoldToggle;
use super::model::{Card, more_label};
use super::row;
use super::said;

impl PlanView {
    pub(super) fn card(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let selected = self.selected.as_deref() == Some(&task_id);
        let open = self.unfolded.contains(&task_id);
        let head = self.card_head(card, cx);
        let said = card.last_said.as_deref().map(|m| said::last_said(m, cx));
        let rows = card
            .rows
            .iter()
            .filter(|row| open || !row.folded)
            .map(|row| {
                let focus = self.focus_mark(format!("row:{}", row.id), cx);
                row::draw(row, focus, &cx.entity(), cx)
            });
        let fold = (card.hidden_rows > 0).then(|| {
            let view = cx.entity();
            let task_id = task_id.clone();
            let label = if open {
                t(cx, common::ACTION_SHOW_LESS_LABEL, &[])
            } else {
                more_label(card.hidden_rows, cx)
            };
            FoldToggle::new(task_id.clone(), open, label, move |_, cx| {
                view.update(cx, |this, cx| this.toggle_fold(&task_id, cx));
            })
        });
        let body = div()
            .flex()
            .flex_col()
            .bg(colours::BG_CHROME.hsla())
            .radius()
            .border_1()
            .border_color(if selected {
                colours::FG.hsla()
            } else {
                card.hue.bands().0.hsla()
            })
            .overflow_hidden()
            .child(head)
            .children(said)
            .children(rows)
            .children(fold)
            .children(self.child_rows("ade-card-children", card, cx));
        let dragged = Dragged {
            task_id: task_id.clone(),
            title: card.title.clone(),
        };
        let body = body
            .id(SharedString::from(format!("ade-card-{task_id}")))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
        let body = body.on_mouse_down(MouseButton::Right, menu_on_right_click(&task_id, cx));
        let mut card_mark = mark("ade-card", body).data("task-id", task_id.clone());
        if selected {
            card_mark = card_mark.data("current", "true");
        }
        // Its own box: the card's border and corners are not the task's.
        let mut task_mark =
            mark("ade-task", div().flex().flex_col().child(card_mark)).data("task-id", task_id);
        if selected {
            task_mark = task_mark.data("selected", "true");
        }
        task_mark
    }

    /// Two lines: the title and key, then the status cell, schedule and estimate.
    fn card_head(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let head_focus = self.focus_mark(format!("card:{task_id}"), cx);
        let adding = self.card_add.as_ref().is_some_and(|a| a.task_id == task_id);
        // The add button lies over the title's end, so it covers neither the key nor reflows.
        let named = div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(6.0))
            .child(self.card_title(card, cx))
            .child(hover_actions(
                "ade-card-actions",
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .flex()
                    .items_center()
                    .child(self.card_add_button(card, cx)),
                HEAD_GROUP,
                &head_focus,
                adding,
            ));
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(named)
            .when(!card.key.is_empty(), |line| {
                line.child(
                    mark(
                        "ade-task-key",
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .font_family(DATA_FONT)
                            .text_scale(TextSize::Sm)
                            .text_color(colours::FG_SUBTLE.hsla())
                            .child(text(card.key.clone())),
                    )
                    .font_data(),
                )
            });
        let second = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(self.status_cell(card, cx))
            .child(mark(
                "ade-card-meta",
                div()
                    .flex_1()
                    .truncate()
                    .text_scale(TextSize::Sm)
                    .line_height(px(14.0))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(card.meta.clone())),
            ))
            .child(mark(
                "ade-head-chips",
                div()
                    .flex()
                    .flex_row()
                    .min_w_0()
                    .overflow_hidden()
                    .items_center()
                    .gap_1()
                    .children(card.tag.map(|tag| tag.draw(card, cx)))
                    .children(
                        (!card.children.is_empty()).then(|| orchestrator_badge(&task_id, true, cx)),
                    )
                    .children(
                        (!card.host_id.is_empty()).then(|| {
                            host_badge(&format!("card-{}", card.task_id), &card.host_id, cx)
                        }),
                    )
                    .children(self.sandbox_chip(&card.task_id, cx))
                    .children(self.op_chip(&card.task_id, cx))
                    .children(self.automation_chip(&card.task_id, cx))
                    .children(
                        card.parent
                            .as_ref()
                            .map(|parent| parent_chip(&task_id, parent, false, cx)),
                    ),
            ))
            .child(mark(
                "ade-time-cell",
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .overflow_hidden()
                    .w(px(2.0 * lengths::CONTROL_H + 6.0))
                    .child(self.estimate_chip(card, cx)),
            ));
        let key_task = task_id.clone();
        let (band, lifted) = card.hue.bands();
        let ground = if self.selected.as_deref() == Some(&task_id) {
            lifted
        } else {
            band
        };
        let head = div()
            .id(SharedString::from(format!("ade-card-head-{task_id}")))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .px_2()
            .h(px(44.))
            .cursor_pointer()
            .bg(ground.hsla())
            .hover(move |style| style.bg(lifted.hsla()))
            .group(HEAD_GROUP)
            .track_focus(&head_focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "menu" || (key.key == "f10" && key.modifiers.shift) {
                    cx.stop_propagation();
                    let at = point(px(HEAD_MENU_X), window.mouse_position().y);
                    this.open_card_menu(&key_task, at, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(task_id.clone());
                cx.notify();
            }))
            .child(mark(
                "ade-row-lead",
                div()
                    .flex_none()
                    .w(px(24.))
                    .child(self.sessions_indicator(card, cx)),
            ))
            .child(mark(
                "ade-head-lines",
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(mark("ade-head-title", title))
                    .child(mark("ade-head-meta", second)),
            ));
        mark("ade-card-head", head).focus(&head_focus)
    }

    /// The title, or the field that renames it; a double-click opens the field.
    pub(super) fn card_title(&self, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        if let Some((task_id, Some(field))) = &self.renaming
            && *task_id == card.task_id
        {
            return div()
                .flex_1()
                .min_w_0()
                .child(field.clone())
                .into_any_element();
        }
        let task_id = card.task_id.clone();
        let body = div()
            .id(SharedString::from(format!("ade-card-title-{task_id}")))
            .flex_1()
            .truncate()
            .text_scale(TextSize::Lg)
            .font_weight(FontWeight::MEDIUM)
            .delayed_tooltip(tooltip(card.title.clone(), None))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    cx.stop_propagation();
                    this.begin_rename(task_id.clone(), cx);
                }
            }))
            .child(text(card.title.clone()));
        mark("ade-card-title", body).into_any_element()
    }
}

pub(super) const HEAD_GROUP: &str = "ade-card-head";
/// Where the menu opens from the keyboard.
pub(super) const HEAD_MENU_X: f32 = 48.;

type RightClick = dyn Fn(&MouseDownEvent, &mut gpui::Window, &mut gpui::App);

/// Opens the task's menu at the pointer.
pub(crate) fn menu_on_right_click(task_id: &str, cx: &mut Context<PlanView>) -> Box<RightClick> {
    let task_id = task_id.to_string();
    Box::new(
        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            this.open_card_menu(&task_id, event.position, window, cx);
        }),
    )
}

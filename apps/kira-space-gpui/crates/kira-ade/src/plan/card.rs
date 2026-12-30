//! A task card: its head and its branch rows.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use kira_core::hosts::host_badge;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{MenuAt, RowMenu as _, bounds_probe, double_press, hint};
use kira_ui::controls::{clipped_tip, hint_of};
use kira_ui::list::{RowLook, list_row};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip;
use kira_ui::scale::{CARD_GRIP_W, Height, Leading, Space, Width};
use kira_ui::style::{KiraStyle as _, TextSize, hover_actions};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};

use super::PlanView;
use super::drag::Dragged;
use super::family::orchestrator_badge;
use super::fold::FoldToggle;
use super::model::{Card, more_label};
use super::row;
use super::said;
use super::status::CellPlace;

impl PlanView {
    pub(super) fn card(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let selected = self.selected.as_deref() == Some(&task_id);
        let open = self.unfolded.contains(&task_id);
        let head = self.card_head(card, cx);
        let said = card.last_said.as_ref().map(|s| said::last_said(s, cx));
        let rows = card
            .rows
            .iter()
            .filter(|row| open || !row.folded)
            .map(|row| {
                let focus = self.stop(format!("row:{}", row.id), cx);
                let pr_focus = self.stop(format!("pr:{}", row.id), cx);
                row::draw(row, focus, &pr_focus, &cx.entity(), cx)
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
        let body = kira_ui::column(Space::S0)
            .bg(colours::BG_CHROME.hsla())
            .radius()
            .framed()
            .border_color(if selected {
                colours::FG.hsla()
            } else {
                card.hue.bands().0.hsla()
            })
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .child(head)
                    .child(bounds_probe(self.head_anchor(&task_id))),
            )
            .children(said)
            .children(rows)
            .children(fold)
            .children(self.child_rows("ade-card-children", false, card, cx));
        let dragged = Dragged {
            task_id: task_id.clone(),
            title: card.title.clone(),
        };
        let body = body
            .id(SharedString::from(format!("ade-card-{task_id}")))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
        let focus = self.focus_mark(format!("card:{task_id}"), cx);
        let body = body.row_menu(&focus, card_menu(&task_id, cx));
        let mut card_mark = mark("ade-card", body).data("task-id", task_id.clone());
        if selected {
            card_mark = card_mark.data("current", "true");
        }
        // Its own box: the card's border and corners are not the task's.
        let mut task_mark =
            mark("ade-task", kira_ui::column(Space::S0).child(card_mark)).data("task-id", task_id);
        if selected {
            task_mark = task_mark.data("selected", "true");
        }
        task_mark
    }

    /// Two lines: the title and key, then the status cell, schedule and estimate.
    fn card_head(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let head_focus = self.stop(format!("card:{task_id}"), cx);
        let adding = self.card_add.as_ref().is_some_and(|a| a.task_id == task_id);
        // The add button lies over the title's end, so it covers neither the key nor reflows.
        let named = kira_ui::row(Space::S3)
            .relative()
            .flex_1()
            .min_w_0()
            .child(self.card_title(card, cx))
            .child(hover_actions(
                "ade-card-actions",
                kira_ui::row(Space::S0)
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .child(self.card_add_button(card, cx)),
                HEAD_GROUP,
                &head_focus,
                adding,
            ));
        let title = kira_ui::row(Space::S3)
            .h(Leading::L18.px())
            .child(named)
            .when(!card.key.is_empty(), |line| {
                line.child(
                    mark(
                        "ade-task-key",
                        hint(card.key.clone())
                            .flex_none()
                            .whitespace_nowrap()
                            .font_data(),
                    )
                    .font_data(),
                )
            });
        let head_chips: Vec<AnyElement> = [
            card.tag.map(|tag| tag.draw(card, cx)),
            (!card.children.is_empty()).then(|| orchestrator_badge(&task_id, true, cx)),
            (!card.host_id.is_empty())
                .then(|| host_badge(&format!("card-{}", card.task_id), &card.host_id, false, cx)),
            self.sandbox_chip(&card.task_id, cx)
                .map(IntoElement::into_any_element),
            self.op_chip(&card.task_id, cx)
                .map(IntoElement::into_any_element),
            self.automation_chip(&card.task_id, cx)
                .map(IntoElement::into_any_element),
            card.parent
                .as_ref()
                .map(|parent| self.parent_chip(&task_id, parent, false, cx)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let second = kira_ui::row(Space::S3)
            .h(Leading::L18.px())
            .child(self.status_cell(card, CellPlace::Card, cx))
            .child(mark(
                "ade-card-meta",
                kira_ui::column(Space::S0)
                    .flex_none()
                    .max_w(Width::W24.px())
                    .line_height(Leading::L14.px())
                    .child(hint_of(clipped_tip(
                        format!("ade-card-meta-{}", card.task_id),
                        card.meta.clone(),
                    ))),
            ))
            .when(!head_chips.is_empty(), |line| {
                line.child(mark(
                    "ade-head-chips",
                    kira_ui::row(Space::S2)
                        .min_w_0()
                        .overflow_hidden()
                        .children(head_chips),
                ))
            })
            .child(mark(
                "ade-time-cell",
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .overflow_hidden()
                    .w(Height::Control.px() * 2. + Space::S3.px())
                    .child(self.estimate_chip(card, cx)),
            ));
        let menu = card_menu(&task_id, cx);
        let view = cx.entity();
        let (band, lifted) = card.hue.bands();
        let ground = if self.selected.as_deref() == Some(&task_id) {
            lifted
        } else {
            band
        };
        let key = format!("ade-card-head-{task_id}");
        list_row("ade-card-head", card.title.clone())
            .focus_key(key)
            .focus_handle(&head_focus)
            .look(RowLook {
                ground: Some(ground.hsla()),
                hover: Some(lifted.hsla()),
                ..RowLook::default()
            })
            .height(Height::BoardRow)
            .group(HEAD_GROUP)
            .row_menu(move |at, window, cx| menu(at, window, cx))
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.selected = Some(task_id.clone());
                    cx.notify();
                });
            })
            .leading(mark(
                "ade-row-lead",
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(px(CARD_GRIP_W))
                    .child(self.sessions_indicator(card, cx)),
            ))
            .body(mark(
                "ade-head-lines",
                kira_ui::column(Space::S1)
                    .flex_1()
                    .min_w_0()
                    .child(mark("ade-head-title", title))
                    .child(mark("ade-head-meta", second)),
            ))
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
            .min_w_0()
            .truncate()
            .text_scale(TextSize::Lg)
            .medium()
            .delayed_tooltip(tooltip(card.title.clone(), None))
            .child(text(card.title.clone()));
        let view = cx.entity();
        let body = double_press(body, move |_, cx| {
            view.update(cx, |this, cx| this.begin_rename(task_id.clone(), cx));
        });
        mark("ade-card-title", body).into_any_element()
    }
}

pub(super) const HEAD_GROUP: &str = "ade-card-head";

/// Opens the task's menu where the row asks for it.
pub(crate) fn card_menu(task_id: &str, cx: &mut Context<PlanView>) -> MenuAt {
    let (view, task_id) = (cx.entity(), task_id.to_string());
    Rc::new(move |at, window, cx| {
        view.update(cx, |this, cx| this.open_card_menu(&task_id, at, window, cx));
    })
}

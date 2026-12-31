//! A task's parent and children: the parent chip, the orchestrator badge and the child rows.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, Stateful, Styled as _, div,
};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, inked, press_face, subtle};
use kira_ui::list::list_row;
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{point_popover, tooltip_card, tooltip_of};
use kira_ui::row;
use kira_ui::scale::{IconSize, Space, Width};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{Side, ruled};
use kira_ui::{icon, mark};
use std::cell::Cell;
use std::rc::Rc;

use super::PlanView;
use super::model::{Card, ParentLine};
use crate::text::count;

pub(crate) fn orchestrator_badge(
    owner: &str,
    icon_only: bool,
    cx: &Context<PlanView>,
) -> AnyElement {
    let label = t(cx, space::ADE_ORCHESTRATOR_BADGE_LABEL, &[]);
    let hint = t(cx, space::ADE_ORCHESTRATOR_BADGE_TOOLTIP, &[]);
    let mut chip = badge("ade-orchestrator-pill")
        .variant(BadgeVariant::Info)
        .icon("organization");
    if !icon_only {
        chip = chip.label(label.clone());
    }
    let body = div()
        .id(SharedString::from(format!("ade-orchestrator-{owner}")))
        .flex_none()
        .delayed_tooltip(tooltip_of(tooltip_card(label.clone()).hint(hint)))
        .child(chip);
    mark("ade-orchestrator-badge", body)
        .role(Role::Image, label)
        .into_any_element()
}

impl PlanView {
    /// An archived parent shows muted and does not select: it is off the board.
    pub(crate) fn parent_chip(
        &self,
        owner: &str,
        parent: &ParentLine,
        icon_only: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hint = if parent.archived {
            t(cx, space::ADE_ORCHESTRATOR_PARENT_ARCHIVED_TOOLTIP, &[])
        } else {
            let open = t(cx, space::ADE_ORCHESTRATOR_PARENT_TOOLTIP, &[]);
            let click = t(cx, space::ADE_ORCHESTRATOR_PARENT_CLICK_TOOLTIP, &[]);
            format!("{open}\n{click}")
        };
        // The task pane is narrow: the parent's title wraps there instead of being cut.
        let wrap = owner == "panel";
        let mut chip = badge("ade-parent-chip-pill").icon("organization");
        if !parent.archived {
            chip = chip.variant(BadgeVariant::Info);
        }
        if !icon_only {
            chip = chip.truncate(!wrap).wrap(wrap).label(parent.title.clone());
        }
        let title = parent.title.clone();
        let element_id = SharedString::from(format!("ade-parent-chip-{owner}"));
        let card = tooltip_card(title.clone()).hint(hint);
        let boxed = |el: Stateful<Div>| {
            el.flex()
                .min_w_0()
                .when(!wrap, |el| el.max_wide(Width::W40))
                .delayed_tooltip(tooltip_of(card))
                .child(chip)
        };
        if parent.archived {
            return mark("ade-parent-chip", boxed(div().id(element_id)))
                .data("archived", "true")
                .into_any_element();
        }
        let id = parent.id.clone();
        let label = t(
            cx,
            space::ADE_ORCHESTRATOR_PARENT_OPEN_ARIA,
            &[("title", Arg::Text(title))],
        );
        let focus = self.stop(format!("parent:{owner}:{}", parent.id), cx);
        let view = cx.entity();
        // The chip lies in a row that presses too.
        let body = boxed(press_face(
            element_id,
            &focus,
            label.clone(),
            move |_, cx| {
                view.update(cx, |this, cx| this.select_task(&id, cx));
            },
        ));
        mark("ade-parent-chip", body)
            .role(Role::Button, label)
            .focus(&focus)
            .into_any_element()
    }

    /// Selects a task, live or archived.
    pub(crate) fn select_task(&mut self, task_id: &str, cx: &mut Context<Self>) {
        self.selected = Some(task_id.to_string());
        self.archived_children = None;
        cx.notify();
    }

    /// One row per child, then the button listing the archived ones.
    pub(crate) fn child_rows(
        &self,
        testid: &'static str,
        wrap: bool,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if card.children.is_empty() && card.archived_children.is_empty() {
            return None;
        }
        let mut list = ruled(Side::Top, Space::S0, None);
        for child in &card.children {
            let (name, tone) = if child.done {
                ("pass-filled", colours::OK)
            } else {
                ("circle-outline", colours::FG_MUTED)
            };
            let label = t(
                cx,
                space::ADE_PLAN_CARD_OPEN_ARIA,
                &[("title", Arg::Text(child.title.clone()))],
            );
            let id = child.id.clone();
            let key = format!("{testid}-{}", child.id);
            let focus = self.stop(format!("child:{key}"), cx);
            let select = Self::press_of(cx, move |this, cx| {
                cx.stop_propagation();
                this.select_task(&id, cx);
            });
            let title = mark(
                "ade-card-child-title",
                inked(colours::FG, child.title.clone())
                    .min_w_0()
                    .when(!wrap, |el| el.flex_1().truncate())
                    .when(wrap, |el| el.whitespace_normal()),
            );
            let step = (!child.step.is_empty()).then(|| {
                badge(format!("{testid}-step-{}", child.id))
                    .wrap(wrap)
                    .label(child.step.clone())
            });
            let content = row(Space::S4).flex_1().min_w_0().child(mark(
                "ade-card-child-mark",
                div().child(icon(name).sized(IconSize::Sm).ink(tone.hsla())),
            ));
            // The task pane stacks the step under the title; a card keeps one line.
            let content = if wrap {
                let held = kira_ui::column(Space::S1).flex_1().min_w_0().items_start();
                content.child(held.child(title).children(step))
            } else {
                content.child(title).children(step)
            };
            let mut button = action_button("ade-card-child")
                .focus_handle(&focus)
                .content(content)
                .name(label)
                .variant(ButtonVariant::Toolbar)
                .size(if wrap {
                    ButtonSize::Row
                } else {
                    ButtonSize::Status
                })
                .align_start()
                .data("task-id", child.id.clone())
                .on_press(move |window, cx| select(window, cx));
            if child.done {
                button = button.data("finished", "true");
            }
            list = list.child(
                kira_ui::column(Space::S0)
                    .id(SharedString::from(key))
                    .child(button),
            );
        }
        if !card.archived_children.is_empty() {
            list = list.child(self.archived_child_toggle(testid, card, cx));
        }
        Some(mark(testid, list).into_any_element())
    }

    fn archived_child_toggle(
        &self,
        testid: &'static str,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = format!("{testid}-{}", card.task_id);
        let label = t(
            cx,
            space::ADE_ORCHESTRATOR_ARCHIVED_CHILDREN_LABEL,
            &[("count", count(card.archived_children.len()))],
        );
        let open = self.archived_children.as_ref().filter(|(k, _)| *k == key);
        let popover = open.map(|(_, button)| {
            let view = cx.weak_entity();
            let mut popover = point_popover("ade-card-archived-list", button.bottom_left())
                .toggle(Rc::new(Cell::new(*button)))
                .flush(true)
                .width(f32::from(Width::W80.px()))
                .on_close(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.archived_children = None;
                        cx.notify();
                    })
                    .ok();
                });
            for (id, title) in &card.archived_children {
                let picked = id.clone();
                let focus = self.stop(format!("archived-child:{key}:{id}"), cx);
                let select = Self::press_of(cx, move |this, cx| {
                    cx.stop_propagation();
                    this.select_task(&picked, cx);
                });
                let row = list_row("ade-card-archived-child", title.clone())
                    .focus_handle(&focus)
                    .focus_key(format!("ade-card-archived-{id}"))
                    .data("task-id", id.clone())
                    .on_press(move |window, cx| select(window, cx));
                popover = popover.child(row);
            }
            popover
        });
        let toggled = key.clone();
        let content = row(Space::S4)
            .child(
                icon("archive")
                    .sized(IconSize::Sm)
                    .ink(colours::FG_SUBTLE.hsla()),
            )
            .child(subtle(label.clone()));
        let view = cx.weak_entity();
        let button = action_button("ade-card-archived-children")
            .focus_key(format!("{key}-archived"))
            .content(content)
            .name(label)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .align_start()
            .on_press_at(move |bounds, _, cx| {
                cx.stop_propagation();
                view.update(cx, |this, cx| {
                    this.archived_children = Some((toggled.clone(), bounds));
                    cx.notify();
                })
                .ok();
            });
        kira_ui::column(Space::S0)
            .id(SharedString::from(format!("{key}-archived")))
            .child(button)
            .children(popover)
            .into_any_element()
    }
}

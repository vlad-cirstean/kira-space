//! A task's parent and children: the parent chip, the orchestrator badge and the child rows.

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::{BadgeVariant, badge, pressable};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{point_popover, tooltip_card, tooltip_of};
use kira_ui::row;
use kira_ui::scale::{IconSize, Space, Width};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};

use super::PlanView;
use super::model::{Card, ParentLine};
use crate::text::count;

/// An archived parent shows muted and does not select: it is off the board.
pub(crate) fn parent_chip(
    owner: &str,
    parent: &ParentLine,
    icon_only: bool,
    cx: &mut Context<PlanView>,
) -> AnyElement {
    let hint = if parent.archived {
        t(cx, space::ADE_ORCHESTRATOR_PARENT_ARCHIVED_TOOLTIP, &[])
    } else {
        let open = t(cx, space::ADE_ORCHESTRATOR_PARENT_TOOLTIP, &[]);
        let click = t(cx, space::ADE_ORCHESTRATOR_PARENT_CLICK_TOOLTIP, &[]);
        format!("{open}\n{click}")
    };
    let mut chip = badge("ade-parent-chip-pill").icon("organization");
    if !parent.archived {
        chip = chip.variant(BadgeVariant::Info);
    }
    if !icon_only {
        chip = chip.truncate(true).label(parent.title.clone());
    }
    let title = parent.title.clone();
    let body = div()
        .id(SharedString::from(format!("ade-parent-chip-{owner}")))
        .flex()
        .min_w_0()
        .max_wide(Width::W40)
        .delayed_tooltip(tooltip_of(tooltip_card(title.clone()).hint(hint)))
        .child(chip);
    if parent.archived {
        return mark("ade-parent-chip", body)
            .data("archived", "true")
            .into_any_element();
    }
    let id = parent.id.clone();
    let label = t(
        cx,
        space::ADE_ORCHESTRATOR_PARENT_OPEN_ARIA,
        &[("title", Arg::Text(title))],
    );
    let body = body
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.select_task(&id, cx);
        }));
    mark("ade-parent-chip", body)
        .role(Role::Button, label)
        .into_any_element()
}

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
        card: &Card,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if card.children.is_empty() && card.archived_children.is_empty() {
            return None;
        }
        let mut list = kira_ui::column(Space::S0)
            .rule_top()
            .border_color(colours::BORDER.hsla());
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
            let body = pressable(SharedString::from(key), &focus, false, Some(select))
                .flex()
                .flex_row()
                .items_center()
                .gap_by(Space::S4)
                .w_full()
                .pad_x(Space::S4)
                .pad_y(Space::S2)
                .cursor_pointer()
                .hover(|style| style.bg(colours::BG_INPUT.hsla()))
                .child(mark(
                    "ade-card-child-mark",
                    div()
                        .text_color(tone.hsla())
                        .child(icon(name).sized(IconSize::Sm)),
                ))
                .child(mark(
                    "ade-card-child-title",
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(text(child.title.clone())),
                ))
                .children((!child.step.is_empty()).then(|| {
                    badge(format!("{testid}-step-{}", child.id)).label(child.step.clone())
                }));
            let mut marked = mark("ade-card-child", body)
                .focus(&focus)
                .data("task-id", child.id.clone())
                .role(Role::Button, label);
            if child.done {
                marked = marked.data("finished", "true");
            }
            list = list.child(marked);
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
        let popover = open.map(|(_, at)| {
            let view = cx.weak_entity();
            let mut popover = point_popover("ade-card-archived-list", *at)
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
                let row_id = SharedString::from(format!("ade-card-archived-{id}"));
                let body = pressable(row_id, &focus, false, Some(select))
                    .pad_x(Space::S4)
                    .pad_y(Space::S2)
                    .cursor_pointer()
                    .hover(|style| style.bg(colours::BG_INPUT.hsla()))
                    .child(div().truncate().child(text(title.clone())));
                popover = popover.child(
                    mark("ade-card-archived-child", body)
                        .focus(&focus)
                        .data("task-id", id.clone())
                        .role(Role::Button, title.clone()),
                );
            }
            popover
        });
        let toggled = key.clone();
        let button = row(Space::S4)
            .id(SharedString::from(format!("{key}-archived")))
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .text_color(colours::FG_SUBTLE.hsla())
            .hover(|style| style.bg(colours::BG_INPUT.hsla()))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.archived_children = Some((toggled.clone(), event.position()));
                cx.notify();
            }))
            .child(icon("archive").sized(IconSize::Sm))
            .child(text(label.clone()));
        div()
            .child(mark("ade-card-archived-children", button).role(Role::Button, label))
            .children(popover)
            .into_any_element()
    }
}

//! Dragging a task card to a day: where it would land, and the plan write of the release.

use kira_core::view::toasts::toast_error;
use kira_ui::column;
use kira_ui::scale::{DRAG_END_H, DROP_SLOT_H, Height, Radius, Space, Width};
use kira_ui::style::KiraStyle as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::IntoFuture;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;

use gpui::{
    AnyElement, App, Bounds, Context, DragMoveEvent, IntoElement, ParentElement as _, Pixels,
    Render, Styled as _, Window, div, px,
};
use kira_ade_state::board::drop::{BandRule, BandSlot, DropTarget, drop_args, resolve_slot};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::common;
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::list::edge_scroll;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::SetPlanArgs;
use kira_wire::bridge;

use super::PlanView;
use super::model::{BandModel, PlanModel};

/// The card being dragged; it draws itself under the pointer.
#[derive(Clone)]
pub(super) struct Dragged {
    pub(super) task_id: String,
    pub(super) title: String,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .max_wide(Width::W70)
            .truncate()
            .round(Radius::Sm)
            .framed()
            .border_color(colours::ACCENT.hsla())
            .bg(colours::BG_ELEVATED.hsla())
            .child(text(self.title.clone()))
    }
}

/// A child of a band's card list; the drop slot has no task.
type Painted = (Option<String>, Bounds<Pixels>);

/// Where bands and their cards were last painted.
#[derive(Default)]
struct Geometry {
    bands: Vec<(i64, Bounds<Pixels>)>,
    cards: HashMap<i64, Vec<Painted>>,
}

impl Geometry {
    fn slots(&self) -> Vec<BandSlot> {
        self.bands
            .iter()
            .map(|(key, bounds)| BandSlot {
                key: *key,
                top: bounds.top().into(),
                bottom: bounds.bottom().into(),
                cards: self
                    .cards
                    .get(key)
                    .into_iter()
                    .flatten()
                    .filter_map(|(id, card)| Some((id.clone()?, card.center().y.into())))
                    .collect(),
            })
            .collect()
    }
}

#[derive(Default)]
pub(super) struct PlanDrag {
    geometry: Rc<RefCell<Geometry>>,
    /// The dragged task and what it is over.
    held: Option<(String, Option<DropTarget>)>,
    write: AsyncAction,
}

impl PlanDrag {
    pub(super) fn active(&self, cx: &App) -> bool {
        self.held.is_some() && cx.has_active_drag()
    }
}

/// The write a release on `target` makes, `None` where it is refused.
fn verdict(model: &PlanModel, dragged: &str, target: Option<&DropTarget>) -> Option<SetPlanArgs> {
    let rules: Vec<BandRule> = model
        .bands
        .iter()
        .map(|b| BandRule {
            key: b.key,
            past: b.past,
            day_off: b.day_off,
        })
        .collect();
    let day_of: HashMap<String, i64> = model
        .bands
        .iter()
        .flat_map(|b| b.cards.iter().map(|c| (c.task_id.clone(), b.key)))
        .collect();
    drop_args(&rules, &day_of, &model.plan, &model.today, dragged, target)
}

impl PlanView {
    /// The slot to draw, while a release there would write.
    pub(super) fn drop_slot(&self, model: &PlanModel, cx: &App) -> Option<DropTarget> {
        let (dragged, target) = self.drag.held.as_ref().filter(|_| cx.has_active_drag())?;
        verdict(model, dragged, target.as_ref())?;
        target.clone()
    }

    pub(super) fn drag_over(&mut self, event: &DragMoveEvent<Dragged>, cx: &mut Context<Self>) {
        let dragged = event.drag(cx).task_id.clone();
        let position = event.event.position;
        let target = event.bounds.contains(&position).then(|| {
            let slots = self.drag.geometry.borrow().slots();
            resolve_slot(&slots, position.y.into(), &dragged)
        });
        let held = Some((dragged, target.flatten()));
        if self.drag.held != held {
            self.drag.held = held;
            cx.notify();
        }
    }

    /// Scrolls while a dragged card rests near the top or bottom edge, frame by frame.
    pub(super) fn auto_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drag.active(cx) {
            return;
        }
        if !edge_scroll(&self.scroll, window) {
            return;
        }
        let pointer = window.mouse_position();
        // The cards moved under a still pointer.
        let slots = self.drag.geometry.borrow().slots();
        if let Some((dragged, target)) = &mut self.drag.held {
            *target = resolve_slot(&slots, pointer.y.into(), dragged);
        }
    }

    pub(super) fn drop_task(&mut self, dragged: &Dragged, cx: &mut Context<Self>) {
        let Some((_, target)) = self.drag.held.take() else {
            return;
        };
        let args = self
            .model(cx)
            .and_then(|model| verdict(&model, &dragged.task_id, target.as_ref()));
        if let Some(args) = args {
            self.write_plan(args, cx);
        }
        cx.notify();
    }

    pub(super) fn write_plan(&mut self, args: SetPlanArgs, cx: &mut Context<Self>) {
        self.set_plan(|this| &mut this.drag.write, args, |_, _| {}, cx);
    }

    /// The one plan write; `slot` holds its progress and refusal.
    pub(super) fn set_plan(
        &mut self,
        slot: fn(&mut Self) -> &mut AsyncAction,
        args: SetPlanArgs,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        // A running write must not swallow this one.
        if slot(self).pending() {
            let call = client::call(bridge::ADE_TASK_SERVICE_SET_PLAN, (args,), cx);
            self.beside(call, error_text, done, cx);
            return;
        }
        slot(self).run(
            cx,
            slot,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_SET_PLAN, (args,), cx);
                async move { call.await }
            },
            move |(), this, cx| done(this, cx),
        );
    }

    /// A write sent beside the running one of its slot; a refusal toasts.
    pub(super) fn beside<T: 'static, E: 'static>(
        &self,
        call: impl IntoFuture<Output = Result<T, E>, IntoFuture: 'static>,
        say: fn(&E) -> String,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let window = self.window.window_id();
        let call = call.into_future();
        cx.spawn(async move |this, cx| {
            let result = call.await;
            this.update(cx, |this, cx| match result {
                Ok(_) => done(this, cx),
                Err(error) => toast_error(window, say(&error), cx),
            })
            .ok();
        })
        .detach();
    }

    /// Why the last plan write was refused, until dismissed.
    pub(super) fn plan_error(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.drag.write.error()?.to_string();
        let view = cx.entity();
        let dismiss = action_button("ade-plan-error-dismiss")
            .label(t(cx, common::ACTION_DISMISS_LABEL, &[]))
            .variant(ButtonVariant::Link)
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.drag.write.reset();
                    cx.notify();
                });
            });
        let body = div()
            .flex()
            .flex_row()
            .gap_by(Space::S4)
            .mb(Space::S4.px())
            .pad(Space::S4)
            .framed()
            .border_color(colours::ERROR.hsla())
            .text_color(colours::ERROR.hsla())
            .child(div().flex_1().child(text(error)))
            .child(dismiss);
        Some(mark("ade-plan-error", body).into_any_element())
    }

    pub(super) fn bands(
        &mut self,
        model: &PlanModel,
        slot: Option<&DropTarget>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let geometry = self.drag.geometry.clone();
        let jump = self.jump_hook();
        let keys: Vec<i64> = model.bands.iter().map(|b| b.key).collect();
        let bands: Vec<_> = model
            .bands
            .iter()
            .map(|band| self.band(band, slot, cx).into_any_element())
            .collect();
        kira_ui::column(Space::S0)
            .on_children_prepainted(move |bounds, _, cx| {
                let placed: Vec<_> = keys.iter().copied().zip(bounds).collect();
                jump.apply(&placed, cx);
                geometry.borrow_mut().bands = placed;
            })
            .children(bands)
    }

    /// A band's cards, with the drop slot where the dragged one would land.
    pub(super) fn band_cards(
        &self,
        band: &BandModel,
        slot: Option<&DropTarget>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let placeholder = || {
            let body = div()
                .h(px(DROP_SLOT_H))
                .round(Radius::Sm)
                .framed()
                .border_dashed()
                .border_color(colours::ACCENT.hsla());
            mark("ade-drop-slot", body).into_any_element()
        };
        let mut ids = Vec::new();
        let mut children = Vec::new();
        for card in &band.cards {
            if matches!(slot, Some(DropTarget::Card(id)) if *id == card.task_id) {
                ids.push(None);
                children.push(placeholder());
            }
            ids.push(Some(card.task_id.clone()));
            children.push(self.card(card, cx).into_any_element());
        }
        if slot == Some(&DropTarget::Band(band.key)) {
            ids.push(None);
            children.push(placeholder());
        }
        let skipped = usize::from(band.weekend);
        let geometry = self.drag.geometry.clone();
        let key = band.key;
        let empty = band.cards.is_empty() && band.spans.is_empty() && band.history.is_empty();
        let list = column(Space::S2)
            .min_h(px(DRAG_END_H))
            .when(!empty, |el| el.pb(Space::S3.px()))
            .relative()
            .children(band.weekend.then(|| kira_ui::hatch(colours::BORDER.hsla())))
            .when(band.weekend && empty, |el| el.min_h(Height::Row.px()))
            .on_children_prepainted(move |bounds, _, _| {
                // The hatch is the first child and no card.
                let cards = ids
                    .iter()
                    .cloned()
                    .zip(bounds.into_iter().skip(skipped))
                    .collect();
                geometry.borrow_mut().cards.insert(key, cards);
            })
            .children(children);
        mark("ade-band-drop", list)
    }
}

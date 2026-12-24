//! Scrolling the Plan to a day, and the history bar shown while days before today are on screen.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, IntoElement, ParentElement as _, Pixels,
    ScrollHandle, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use gpui_component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use kira_ade_state::board::calendar::{LATER, iso_to_offset};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::action_button;
use kira_ui::tokens::colours;
use kira_ui::{mark, text};

use super::PlanView;

/// How far below the top today's band sits once history counts as on screen.
const BELOW: f32 = 30.;
const DATE: &str = "%Y-%m-%d";

/// Where a jump leaves its day, below the top of the scroll area.
const AT_TOP: f32 = 2.;
/// Opening history keeps today in view, the newest entries above it.
const OPENED: f32 = 60.;

#[derive(Default)]
pub(super) struct Jump {
    /// The day the next paint scrolls to, and its inset.
    pending: Rc<Cell<Option<(i64, f32)>>>,
    /// Today's band starts below the line: history is on screen.
    below: bool,
    /// Days of history loaded past the setting.
    pub(super) reach: Option<i64>,
    date: Option<(Entity<DatePickerState>, Subscription)>,
}

/// What the paint of the bands needs to place a jump.
pub(super) struct Hook {
    pending: Rc<Cell<Option<(i64, f32)>>>,
    below: bool,
    scroll: ScrollHandle,
    view: WeakEntity<PlanView>,
}

impl Hook {
    pub(super) fn apply(&self, bands: &[(i64, Bounds<Pixels>)], cx: &mut App) {
        let top_of = |day: i64| bands.iter().find(|(key, _)| *key == day).map(|b| b.1.top());
        let top = self.scroll.bounds().top();
        let mut moved = px(0.);
        if let Some((day, inset)) = self.pending.get()
            && let Some(at) = top_of(day)
        {
            self.pending.set(None);
            let mut offset = self.scroll.offset();
            let next = (offset.y + top + px(inset) - at).clamp(-self.scroll.max_offset().y, px(0.));
            moved = next - offset.y;
            offset.y = next;
            self.scroll.set_offset(offset);
        }
        let below = top_of(0).is_some_and(|at| at + moved > top + px(BELOW));
        if below == self.below && moved == px(0.) {
            return;
        }
        let view = self.view.clone();
        cx.defer(move |cx| {
            view.update(cx, |this, cx| {
                this.jump.below = below;
                cx.notify();
            })
            .ok();
        });
    }
}

impl PlanView {
    pub(super) fn jump_hook(&self) -> Hook {
        Hook {
            pending: self.jump.pending.clone(),
            below: self.jump.below,
            scroll: self.scroll.clone(),
            view: self.view.clone(),
        }
    }

    pub(super) fn open_history(&mut self, cx: &mut Context<Self>) {
        self.show_history = true;
        self.jump.pending.set(Some((0, OPENED)));
        cx.notify();
    }

    pub(super) fn hide_history(&mut self, cx: &mut Context<Self>) {
        self.show_history = false;
        self.jump.reach = None;
        self.jump.below = false;
        let mut offset = self.scroll.offset();
        offset.y = px(0.);
        self.scroll.set_offset(offset);
        cx.notify();
    }

    /// Brings a day to the top, loading history as far back as it needs.
    pub(super) fn reveal_day(&mut self, day: i64, cx: &mut Context<Self>) {
        if day < 0 {
            self.show_history = true;
            let loaded = self
                .jump
                .reach
                .unwrap_or_else(|| SettingsStore::get(cx).ade.history_days);
            self.jump.reach = Some(loaded.max(2 - day));
        }
        let window = self
            .model(cx)
            .is_some_and(|model| model.bands.iter().any(|band| band.key == day));
        let shown = if window || day < 0 { day } else { LATER };
        self.jump.pending.set(Some((shown, AT_TOP)));
        cx.notify();
    }

    pub(super) fn ensure_date_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_history || self.jump.date.is_some() {
            return;
        }
        let state = cx.new(|cx| DatePickerState::new(window, cx).date_format(DATE));
        let changed = cx.subscribe(&state, |this: &mut Self, _, event, cx| {
            let DatePickerEvent::Change(value) = event;
            let picked = value.date().format(DATE);
            let today = this.model(cx).map(|model| model.today);
            if let (Some(iso), Some(today)) = (picked, today) {
                this.reveal_day(iso_to_offset(&today, &iso), cx);
            }
        });
        self.jump.date = Some((state, changed));
    }

    /// Shown while history is open and today has scrolled down past the line.
    pub(super) fn history_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.show_history || !self.jump.below {
            return None;
        }
        let (state, _) = self.jump.date.as_ref()?;
        let placeholder = "YYYY-MM-DD";
        kira_ui::mark::painted(placeholder);
        if let Some(picked) = state.read(cx).date().format(DATE) {
            kira_ui::mark::painted(&picked);
        }
        let field = DatePicker::new(state).placeholder(placeholder);
        let hide = cx.entity();
        let current = cx.entity();
        let body = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .bg(colours::BG_ELEVATED.hsla())
            .child(text(t(cx, common::MODULE_HISTORY_LABEL, &[])))
            .child(text(t(cx, space::ADE_PLAN_HISTORY_GO_TO_LABEL, &[])))
            .child(mark("ade-go-to-date", div().w(px(160.)).child(field)))
            .child(div().flex_1())
            .child(
                action_button("ade-hide-history")
                    .icon("eye-closed")
                    .label(t(cx, space::ADE_PLAN_HISTORY_HIDE_LABEL, &[]))
                    .on_press(move |_, cx| hide.update(cx, |this, cx| this.hide_history(cx))),
            )
            .child(
                action_button("ade-current-work")
                    .icon("arrow-right")
                    .label(t(cx, space::ADE_PLAN_HISTORY_CURRENT_LABEL, &[]))
                    .on_press(move |_, cx| {
                        current.update(cx, |this, cx| this.reveal_day(0, cx));
                    }),
            );
        Some(mark("ade-history-bar", body))
    }
}

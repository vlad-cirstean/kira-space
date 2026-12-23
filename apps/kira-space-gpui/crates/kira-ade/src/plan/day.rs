//! A day's context menu, and the confirm that moves its tasks when it is taken off.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Styled as _, Window, div,
};
use kira_ade_state::board::calendar::{Calendar, DayChange, DayMenu, day_menu};
use kira_ade_state::board::drop::shift_args;
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::SetPlanArgs;
use kira_wire::bridge;
use kira_wire::model::{AdePatch, SettingsPatch};

use super::PlanView;
use super::model::BandModel;
use crate::text::{count, day_label};

/// The open question: move these tasks off the day just taken off.
struct Question {
    body: String,
    ids: Vec<String>,
    to: i64,
}

#[derive(Default)]
pub(super) struct DayOff {
    question: Option<Question>,
    write: AsyncAction,
}

/// What the menu of one band needs after the band is gone from the frame.
#[derive(Clone)]
struct Day {
    key: i64,
    label: String,
    starts: Vec<String>,
}

impl PlanView {
    pub(super) fn band_label(
        &self,
        band: &BandModel,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let day = Day {
            key: band.key,
            label: band.label.clone(),
            starts: band.starts.clone(),
        };
        let body = div()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.open_day_menu(&day, event.position, window, cx);
                }),
            )
            .child(text(band.label.clone()));
        mark("ade-band-label", body)
    }

    fn open_day_menu(
        &mut self,
        day: &Day,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(model) = self.model(cx) else { return };
        let settings = SettingsStore::get(cx).ade;
        let calendar = Calendar::new(&model.today, &settings);
        let starts = day.starts.len();
        let Some(menu) = day_menu(&calendar, &settings, &model.today, day.key, starts) else {
            return;
        };
        let Some(overlays) = OverlayRegistry::of(window.window_handle().window_id(), cx) else {
            return;
        };
        let label = match menu.change {
            DayChange::WorkingDay => space::ADE_BOARD_DAY_MENU_WORKING_DAY_LABEL,
            DayChange::Weekend => space::ADE_BOARD_DAY_MENU_WEEKEND_LABEL,
            DayChange::WorkThisDay => space::ADE_BOARD_DAY_MENU_WORK_THIS_DAY_LABEL,
            DayChange::DayOff => space::ADE_BOARD_DAY_MENU_DAY_OFF_LABEL,
        };
        let entry = Entry {
            id: "ade-day-toggle".into(),
            label: t(cx, label, &[]).into(),
            ..Entry::default()
        };
        let view = cx.entity();
        let asked = day.clone();
        let items = vec![
            MenuItem::Label(day.label.clone().into()),
            MenuItem::item(entry, move |cx| {
                view.update(cx, |this, cx| this.change_day(&asked, &menu, cx));
            }),
        ];
        overlays
            .menu
            .update(cx, |m, cx| m.open_at(at, items, None, cx));
    }

    fn change_day(&mut self, day: &Day, menu: &DayMenu, cx: &mut Context<Self>) {
        let patch = SettingsPatch {
            ade: Some(AdePatch {
                off_days: menu.off_days.clone(),
                work_weekend_days: menu.work_weekend_days.clone(),
                ..AdePatch::default()
            }),
            ..SettingsPatch::default()
        };
        SettingsStore::patch(patch, cx);
        if !menu.confirm {
            return;
        }
        let Some(model) = self.model(cx) else { return };
        let calendar = Calendar::new(&model.today, &SettingsStore::get(cx).ade);
        let to = calendar.next_work(day.key);
        let body = t(
            cx,
            space::ADE_DAY_OFF_CONFIRM_BODY,
            &[
                ("day", Arg::Text(day.label.clone())),
                ("count", count(day.starts.len())),
                ("to", Arg::Text(day_label(&calendar, to, cx))),
            ],
        );
        self.day_off.write.reset();
        self.day_off.question = Some(Question {
            body,
            ids: day.starts.clone(),
            to,
        });
        cx.notify();
    }

    fn move_day(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.model(cx) else { return };
        let Some(question) = &self.day_off.question else {
            return;
        };
        let args: SetPlanArgs = shift_args(&model.plan, &model.today, &question.ids, question.to);
        let call = client::call(bridge::ADE_TASK_SERVICE_SET_PLAN, (args,), cx);
        self.day_off.write.run(
            cx,
            |this: &mut Self| &mut this.day_off.write,
            |_| async move { call.await },
            |(), this, cx| {
                this.day_off.question = None;
                cx.notify();
            },
        );
    }

    fn close_day_off(&mut self, cx: &mut Context<Self>) {
        self.day_off.question = None;
        cx.notify();
    }

    /// The shared confirm has fixed test ids and a Cancel the web dialog does not have.
    pub(super) fn day_off_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let question = self.day_off.question.as_ref()?;
        let view = cx.entity();
        let yes = action_button("ade-confirm-yes")
            .label(t(cx, space::COMMON_MOVE_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .pending(self.day_off.write.pending())
            .focus_key("ade-confirm-yes")
            .on_press(move |_, cx| view.update(cx, |this, cx| this.move_day(cx)));
        let close = cx.entity();
        let mut shell = dialog(
            "ade-confirm-dialog",
            t(cx, space::ADE_DAY_OFF_CONFIRM_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Sm)
        .on_close(move |_, cx| close.update(cx, |this, cx| this.close_day_off(cx)))
        .body(div().child(text(question.body.clone())));
        if let Some(error) = self.day_off.write.error() {
            let line = div()
                .text_color(colours::ERROR.hsla())
                .child(text(error.to_string()));
            shell = shell.body(mark("ade-confirm-error", line));
        }
        Some(shell.footer(yes).into_any_element())
    }
}

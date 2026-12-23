//! A day's context menu, and the question that moves its tasks when it is taken off.

use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    Pixels, Point, Window, div,
};
use kira_ade_state::board::calendar::{Calendar, DayChange, DayMenu, day_menu};
use kira_ade_state::board::drop::shift_args;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_query::client;
use kira_ui::{mark, text};
use kira_wire::adewire::SetPlanArgs;
use kira_wire::bridge;
use kira_wire::model::{AdePatch, SettingsPatch};

use super::PlanView;
use super::model::BandModel;
use crate::confirm::{Question, Yes};
use crate::text::{count, day_label};
use kira_core::view::overlays::open_menu;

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
        open_menu(window, at, items, cx);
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
        let ids = day.starts.clone();
        let write = move |this: &mut Self, cx: &mut Context<Self>| {
            let args: SetPlanArgs = shift_args(&model.plan, &model.today, &ids, to);
            this.confirm.write.run(
                cx,
                |this: &mut Self| &mut this.confirm.write,
                move |cx| {
                    let call = client::call(bridge::ADE_TASK_SERVICE_SET_PLAN, (args,), cx);
                    async move { call.await }
                },
                |(), this, cx| this.close_question(cx),
            );
        };
        self.ask(
            Question {
                title: t(cx, space::ADE_DAY_OFF_CONFIRM_TITLE, &[]),
                body,
                yes: t(cx, space::COMMON_MOVE_LABEL, &[]),
                danger: false,
                run: Yes::Write(Rc::new(write)),
            },
            cx,
        );
    }
}

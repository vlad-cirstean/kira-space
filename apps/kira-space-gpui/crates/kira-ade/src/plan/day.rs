//! A day band's bar, head and warnings, its context menu, and the question that moves its tasks
//! when it is taken off.

use kira_ui::row;
use kira_ui::scale::{DAY_RAIL_OUT, DAY_RAIL_TODAY_W, DAY_RAIL_W, Leading, Space};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Fill, Hsla, IntoElement, ParentElement as _, Pixels,
    Point, Styled as _, Window, div, px,
};
use kira_ade_state::board::calendar::{Calendar, DayChange, DayMenu, LATER, day_menu};
use kira_ade_state::board::drop::shift_args;
use kira_core::dialogs::confirm::{Question, Run};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::confirm::ask;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{ButtonVariant, MenuAt, RowMenu as _, action_button, pressable, tint};
use kira_ui::overlay::ConfirmIds;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::bridge;
use kira_wire::model::{AdePatch, SettingsPatch};

use super::PlanView;
use super::model::BandModel;
use crate::text::{count, day_label};
use kira_core::view::overlays::open_menu;

/// What the menu of one band needs after the band is gone from the frame.
#[derive(Clone)]
struct Day {
    key: i64,
    label: String,
    starts: Vec<String>,
}

/// `--color-today` and `--color-day-bar` of the ADE tones.
fn rule_colour(today: bool) -> Fill {
    let share = if today { 0.35 } else { 0.18 };
    colours::BORDER
        .hsla()
        .blend(tint(colours::FG, share))
        .into()
}

/// The bar beside a day, wider on today.
pub(super) fn day_bar(today: bool) -> impl IntoElement {
    let body = div()
        .absolute()
        .left(px(-DAY_RAIL_OUT))
        .top(Space::S2.px())
        .bottom(Space::S2.px())
        .w(px(if today { DAY_RAIL_TODAY_W } else { DAY_RAIL_W }))
        .rounded_full()
        .bg(rule_colour(today));
    mark("ade-day-bar", body)
}

impl PlanView {
    pub(super) fn band_head(
        &self,
        band: &BandModel,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let greyed = band.weekend || band.day_off;
        let empty = band.cards.is_empty() && band.spans.is_empty() && band.history.is_empty();
        let label = if band.today {
            colours::FG
        } else if greyed {
            colours::FG_SUBTLE
        } else if band.overdue.is_some() {
            colours::STATUS_AMBER
        } else if empty || band.past {
            colours::FG_SUBTLE
        } else {
            colours::FG
        };
        let sub = if band.day_off {
            t(cx, common::OFF_STATUS, &[])
        } else {
            band.hours.clone()
        };
        let sub_colour = if greyed {
            colours::FG_SUBTLE
        } else if band.over_limit {
            colours::STATUS_RED
        } else {
            colours::FG_MUTED
        };
        let rule = if band.today {
            rule_colour(true)
        } else if band.monday || band.key == LATER {
            colours::BORDER.hsla().into()
        } else {
            tint(colours::BORDER, 0.5).into()
        };
        let body = row(Space::S4)
            .pad_x(Space::S2)
            .pad_y(Space::S2)
            .text_scale(TextSize::Sm)
            .child(
                div()
                    .whitespace_nowrap()
                    .text_scale(TextSize::Md)
                    .line_height(Leading::L18.px())
                    .medium()
                    .text_color(label.hsla())
                    .when(band.day_off, |el| el.line_through())
                    .child(self.band_label(band, cx)),
            )
            .when(!sub.is_empty(), |el| {
                el.child(div().text_color(sub_colour.hsla()).child(text(sub.clone())))
            })
            .child(mark("ade-band-rule", div().h_px().flex_1().bg(rule)));
        mark("ade-band-head", body)
    }

    /// The overdue and over-limit lines of a day, each with the move that clears it.
    pub(super) fn band_warnings(
        &self,
        band: &BandModel,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let line = |colour: Hsla, note: &str| {
            row(Space::S4)
                .text_color(colour)
                .child(text(note.to_string()))
        };
        let mut lines = Vec::new();
        if let Some((ids, note)) = &band.overdue {
            let (view, ids) = (cx.entity(), ids.clone());
            let button = action_button("ade-band-rollover")
                .label(t(cx, space::ADE_BOARD_TASK_MENU_MOVE_TODAY_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| this.shift_tasks(&ids, None, cx));
                });
            let body = line(colours::STATUS_AMBER.hsla(), note).child(button);
            lines.push(body.into_any_element());
        }
        if let Some(over) = &band.overflow {
            let (view, ids, to) = (cx.entity(), over.ids.clone(), over.to);
            let button = action_button("ade-band-overflow-move")
                .label(over.label.clone())
                .variant(ButtonVariant::DialogDanger)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| this.shift_tasks(&ids, Some(to), cx));
                });
            let body = line(colours::STATUS_RED.hsla(), &over.note).child(button);
            lines.push(body.into_any_element());
        }
        lines
    }

    /// Moves tasks to a day, today's first working one when none is given.
    fn shift_tasks(&mut self, ids: &[String], to: Option<i64>, cx: &mut Context<Self>) {
        let Some(model) = self.model(cx) else { return };
        let to = to.unwrap_or_else(|| {
            Calendar::new(&model.today, &SettingsStore::get(cx).ade).first_work(0)
        });
        self.write_plan(shift_args(&model.plan, &model.today, ids, to), cx);
    }

    fn band_label(&self, band: &BandModel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let day = Day {
            key: band.key,
            label: band.label.clone(),
            starts: band.starts.clone(),
        };
        let focus = self
            .focus_mark(format!("day:{}", band.key), cx)
            .tab_stop(true);
        let view = cx.entity();
        let open: MenuAt = Rc::new(move |at, window, cx| {
            view.update(cx, |this, cx| this.open_day_menu(&day, at, window, cx));
        });
        let body = pressable(("ade-band-label", band.key as u64), &focus, false, None)
            .row_menu(&focus, open)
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
        let args = shift_args(&model.plan, &model.today, &day.starts, to);
        let move_tasks: Run = Box::new(move |cx: &mut App| {
            let call = client::call(bridge::ADE_TASK_SERVICE_SET_PLAN, (args,), cx);
            cx.background_spawn(async move { call.await.map(drop).map_err(|e| error_text(&e)) })
        });
        let question = Question {
            run: Some(move_tasks),
            ..Question::plain(
                t(cx, space::ADE_DAY_OFF_CONFIRM_TITLE, &[]),
                body,
                t(cx, space::COMMON_MOVE_LABEL, &[]),
            )
        };
        let ids = ConfirmIds {
            dialog: "ade-confirm-dialog".into(),
            confirm: "ade-confirm-yes".into(),
            close: "ade-confirm-close".into(),
            error: "ade-confirm-error".into(),
        };
        ask(question.ids(ids), self.window.window_id(), cx, |_| {});
    }
}

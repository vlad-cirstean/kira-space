//! A day band's bar, head and warnings, its context menu, and the question that moves its tasks
//! when it is taken off.

use kira_ui::row;
use kira_ui::scale::{DAY_RAIL_OUT, DAY_RAIL_TODAY_W, DAY_RAIL_W, Height, Leading, Space};
use kira_ui::scale::{DAY_RULE_SHARE, MIDWEEK_RULE_ALPHA, TODAY_RULE_SHARE};
use kira_ui::{rail_bar, rule_line};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Fill, IntoElement, ParentElement as _, Pixels,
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
use kira_ui::controls::{
    ButtonVariant, Face, FaceKind, MenuAt, RowMenu as _, action_button, clipped, inked, press, tint,
};
use kira_ui::overlay::tooltip_card;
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
    let share = if today {
        TODAY_RULE_SHARE
    } else {
        DAY_RULE_SHARE
    };
    colours::BORDER
        .hsla()
        .blend(tint(colours::FG, share))
        .into()
}

/// The bar beside a day, wider on today.
pub(super) fn day_bar(today: bool) -> impl IntoElement {
    let width = if today { DAY_RAIL_TODAY_W } else { DAY_RAIL_W };
    let body = rail_bar(width, rule_colour(today))
        .absolute()
        .left(px(-DAY_RAIL_OUT))
        .top(Space::S2.px())
        .bottom(Space::S2.px());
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
            tint(colours::BORDER, MIDWEEK_RULE_ALPHA).into()
        };
        let body = row(Space::S4)
            .pad_x(Space::S2)
            .tall(Height::Row)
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
                el.child(inked(sub_colour, sub.clone()))
            })
            .child(mark("ade-band-rule", rule_line(rule)));
        mark("ade-band-head", body)
    }

    /// The overdue and over-limit lines of a day, each with the move that clears it.
    pub(super) fn band_warnings(
        &self,
        band: &BandModel,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let line = |colour, note: &str| row(Space::S4).child(inked(colour, note.to_string()));
        let mut lines = Vec::new();
        if let Some((ids, note)) = &band.overdue {
            let (view, ids) = (cx.entity(), ids.clone());
            let button = action_button("ade-band-rollover")
                .label(t(cx, space::ADE_BOARD_TASK_MENU_MOVE_TODAY_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| this.shift_tasks(&ids, None, cx));
                });
            let body = line(colours::STATUS_AMBER, note).child(button);
            lines.push(body.into_any_element());
        }
        if let Some(over) = &band.overflow {
            let (view, ids, to) = (cx.entity(), over.ids.clone(), over.to);
            let button = action_button("ade-band-overflow-move")
                .content(clipped(over.label.clone()))
                .name(over.label.clone())
                .tooltip(tooltip_card(over.label.clone()))
                .variant(ButtonVariant::DialogDanger)
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| this.shift_tasks(&ids, Some(to), cx));
                });
            let body = line(colours::STATUS_RED, &over.note).child(div().min_w_0().child(button));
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

    /// Opens the menu of `band`'s day.
    pub(super) fn day_menu_opener(&self, band: &BandModel, cx: &mut Context<Self>) -> MenuAt {
        let day = Day {
            key: band.key,
            label: band.label.clone(),
            starts: band.starts.clone(),
        };
        let view = cx.entity();
        Rc::new(move |at, window, cx| {
            view.update(cx, |this, cx| this.open_day_menu(&day, at, window, cx));
        })
    }

    fn band_label(&self, band: &BandModel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let focus = self.stop(format!("day:{}", band.key), cx);
        let open = self.day_menu_opener(band, cx);
        let face = Face::new(FaceKind::Row).hover(None);
        let body = press(("ade-band-label", band.key as u64), &focus, face, None)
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
        let entry = Entry::plain("ade-day-toggle", t(cx, label, &[]));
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
        ask(
            question.ids(crate::confirm_ids()),
            self.window.window_id(),
            cx,
            |_| {},
        );
    }
}

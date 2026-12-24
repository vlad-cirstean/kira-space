//! A date and time picker: days, months and years, with a time row under them.

use gpui::prelude::*;
use gpui::{AnyElement, Context, Focusable, Pixels, Point, SharedString, Window, div, px};
use kira_core::clock::Clock;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::celleditor::{self as cells, CellFormat, DateParts, Zone};
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::forms::form_input;
use kira_ui::overlay::tooltip_card;
use kira_ui::{mark, text};

use super::CellPanel;
use crate::view::say;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Days,
    Months,
    Years,
}

#[derive(Clone, Copy)]
pub(super) struct Picker {
    pub(super) at: Point<Pixels>,
    mode: Mode,
    /// The month browsed to, until the value moves to another one.
    view: Option<(i32, i32)>,
    /// The value's month at the last draw.
    seen: Option<(i32, i32)>,
}

impl Picker {
    pub(super) fn at(at: Point<Pixels>) -> Self {
        Self {
            at,
            mode: Mode::Days,
            view: None,
            seen: None,
        }
    }
}

const MONTHS: [(Message, Message); 12] = [
    (
        studio::DATE_TIME_PICKER_MONTH_JANUARY_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_JANUARY_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_FEBRUARY_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_FEBRUARY_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_MARCH_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_MARCH_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_APRIL_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_APRIL_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_MAY_LABEL,
        studio::DATE_TIME_PICKER_MONTH_MAY_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_JUNE_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_JUNE_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_JULY_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_JULY_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_AUGUST_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_AUGUST_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_SEPTEMBER_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_SEPTEMBER_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_OCTOBER_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_OCTOBER_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_NOVEMBER_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_NOVEMBER_LABEL,
    ),
    (
        studio::DATE_TIME_PICKER_MONTH_DECEMBER_LABEL,
        studio::DATE_TIME_PICKER_MONTH_SHORT_DECEMBER_LABEL,
    ),
];

const WEEKDAYS: [Message; 7] = [
    studio::DATE_TIME_PICKER_WEEKDAY_MONDAY_LABEL,
    studio::DATE_TIME_PICKER_WEEKDAY_TUESDAY_LABEL,
    studio::DATE_TIME_PICKER_WEEKDAY_WEDNESDAY_LABEL,
    studio::DATE_TIME_PICKER_WEEKDAY_THURSDAY_LABEL,
    studio::DATE_TIME_PICKER_WEEKDAY_FRIDAY_LABEL,
    studio::DATE_TIME_PICKER_WEEKDAY_SATURDAY_LABEL,
    studio::DATE_TIME_PICKER_WEEKDAY_SUNDAY_LABEL,
];

fn flag(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

fn now_parts(zone: Zone, cx: &gpui::App) -> Option<DateParts> {
    cells::date_parts(Clock::now(cx).as_millisecond(), zone, &Clock::zone(cx))
}

impl CellPanel {
    fn value_parts(&self, format: CellFormat, cx: &gpui::App) -> Option<DateParts> {
        let (ms, _) = cells::parse_timestamp(format, &self.buffer.doc)?;
        cells::date_parts(ms, self.time.zone, &Clock::zone(cx))
    }

    /// Writes the picked fields over the value's own.
    fn choose(
        &mut self,
        change: impl FnOnce(&mut DateParts),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let format = self.format(cx);
        let Some(mut parts) = self
            .value_parts(format, cx)
            .or_else(|| now_parts(self.time.zone, cx))
        else {
            return;
        };
        change(&mut parts);
        let local = Clock::zone(cx);
        let Some(ms) = cells::instant_of(parts, self.time.zone, &local) else {
            return;
        };
        if let Some(doc) = self.set_instant(format, ms, cx) {
            self.time.stale();
            self.write(doc, window, cx);
        }
    }

    /// The instant of the clock, milliseconds and all.
    fn choose_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.format(cx);
        let now = Clock::now(cx).as_millisecond();
        if let Some(doc) = self.set_instant(format, now, cx) {
            self.time.stale();
            self.write(doc, window, cx);
        }
    }

    fn cell(
        &self,
        testid: &'static str,
        label: impl Into<SharedString>,
        flags: (Option<bool>, bool),
        press: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = cx.entity().downgrade();
        let (in_month, selected) = flags;
        let label: SharedString = label.into();
        // Cells repeat their test id: each needs its own element and focus.
        let key: SharedString = format!("{testid}:{in_month:?}:{label}").into();
        let button = action_button(testid)
            .focus_key(key.clone())
            .label(label)
            .variant(ButtonVariant::Ghost)
            .data("selected", flag(selected))
            .on_press(move |window, cx| {
                panel.update(cx, |panel, cx| press(panel, window, cx)).ok();
            });
        let button = match in_month {
            Some(in_month) => button.data("in-month", flag(in_month)),
            None => button,
        };
        div().id(key).child(button).into_any_element()
    }

    fn show_month(
        &mut self,
        view: (i32, i32),
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.time.calendar, cx);
        if let Some(picker) = &mut self.time.picker {
            picker.view = Some(view);
            picker.mode = mode;
        }
        cx.notify();
    }

    pub(super) fn date_picker(
        &mut self,
        format: CellFormat,
        mut picker: Picker,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.value_parts(format, cx);
        let value_month = selected.map(|parts| (parts.year, parts.month));
        if picker.seen != value_month {
            (picker.seen, picker.view, picker.mode) = (value_month, None, Mode::Days);
            self.time.picker = Some(picker);
        }
        let Some(anchor) = selected.or_else(|| now_parts(self.time.zone, cx)) else {
            return div().into_any_element();
        };
        let (year, month) = picker.view.unwrap_or((anchor.year, anchor.month));
        let block = year.div_euclid(16) * 16;
        let month_name =
            |m: i32, cx: &gpui::App| say(MONTHS[usize::try_from(m - 1).unwrap_or(0)].0, cx);
        let (label, previous, next) = match picker.mode {
            Mode::Days => (
                format!("{} {year}", month_name(month, cx)),
                studio::DATE_TIME_PICKER_PREVIOUS_MONTH_TOOLTIP,
                studio::DATE_TIME_PICKER_NEXT_MONTH_TOOLTIP,
            ),
            Mode::Months => (
                year.to_string(),
                studio::DATE_TIME_PICKER_PREVIOUS_YEAR_TOOLTIP,
                studio::DATE_TIME_PICKER_NEXT_YEAR_TOOLTIP,
            ),
            Mode::Years => (
                format!("{block}–{}", block + 15),
                studio::DATE_TIME_PICKER_PREVIOUS_YEARS_TOOLTIP,
                studio::DATE_TIME_PICKER_NEXT_YEARS_TOOLTIP,
            ),
        };
        let mode = picker.mode;
        let moved = move |by: i32| match mode {
            Mode::Days => {
                let at = year * 12 + month - 1 + by;
                (at.div_euclid(12), at.rem_euclid(12) + 1)
            }
            Mode::Months => (year + by, month),
            Mode::Years => (year + 16 * by, month),
        };
        let panel = cx.entity().downgrade();
        let arrow = |testid: &'static str, glyph: &'static str, tip: Message, by: i32| {
            let panel = panel.clone();
            action_button(testid)
                .icon(glyph)
                .variant(ButtonVariant::Toolbar)
                .name(say(tip, cx))
                .tooltip(tooltip_card(say(tip, cx)))
                .on_press(move |window, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            panel.show_month(moved(by), mode, window, cx)
                        })
                        .ok();
                })
        };
        let cycle = match mode {
            Mode::Days => Mode::Months,
            Mode::Months => Mode::Years,
            Mode::Years => Mode::Days,
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(arrow(
                "datetime-picker-prev-month",
                "chevron-left",
                previous,
                -1,
            ))
            .child(
                action_button("datetime-picker-month")
                    .label(SharedString::from(label))
                    .variant(ButtonVariant::Ghost)
                    .tooltip(tooltip_card(say(
                        studio::DATE_TIME_PICKER_CYCLE_VIEW_TOOLTIP,
                        cx,
                    )))
                    .on_press({
                        let panel = panel.clone();
                        move |window, cx| {
                            panel
                                .update(cx, |panel, cx| {
                                    panel.show_month((year, month), cycle, window, cx);
                                })
                                .ok();
                        }
                    }),
            )
            .child(arrow(
                "datetime-picker-next-month",
                "chevron-right",
                next,
                1,
            ));
        let grid = div().flex().flex_wrap();
        let grid = match mode {
            Mode::Days => {
                let mut grid = grid;
                for day in WEEKDAYS {
                    grid = grid.child(div().w(gpui::relative(1.0 / 7.0)).child(text(say(day, cx))));
                }
                for cell in cells::day_cells(year, month) {
                    let chosen = selected.is_some_and(|s| {
                        (s.year, s.month, s.day) == (cell.year, cell.month, cell.day)
                    });
                    let button = self.cell(
                        "datetime-picker-day",
                        cell.day.to_string(),
                        (Some(cell.in_month), chosen),
                        move |panel, window, cx| {
                            panel.choose(
                                |p| (p.year, p.month, p.day) = (cell.year, cell.month, cell.day),
                                window,
                                cx,
                            );
                        },
                        cx,
                    );
                    grid = grid.child(div().w(gpui::relative(1.0 / 7.0)).child(button));
                }
                grid
            }
            Mode::Months => {
                let mut grid = grid;
                for (number, (_, short)) in (1..).zip(MONTHS) {
                    let button = self.cell(
                        "datetime-picker-month-cell",
                        say(short, cx),
                        (None, number == month),
                        move |panel, window, cx| {
                            panel.show_month((year, number), Mode::Days, window, cx);
                        },
                        cx,
                    );
                    grid = grid.child(div().w(gpui::relative(1.0 / 3.0)).child(button));
                }
                grid
            }
            Mode::Years => {
                let mut grid = grid;
                for number in block..block + 16 {
                    let button = self.cell(
                        "datetime-picker-year-cell",
                        number.to_string(),
                        (None, number == year),
                        move |panel, window, cx| {
                            panel.show_month((number, month), Mode::Months, window, cx);
                        },
                        cx,
                    );
                    grid = grid.child(div().w(gpui::relative(0.25)).child(button));
                }
                grid
            }
        };
        let body = div()
            .track_focus(&self.time.calendar)
            .flex()
            .flex_col()
            .gap_1()
            .child(head)
            .child(mark("datetime-picker-mode", grid).data(
                "mode",
                match mode {
                    Mode::Days => "days",
                    Mode::Months => "months",
                    Mode::Years => "years",
                },
            ))
            .child(self.time_row(cx));
        mark("datetime-picker", body).into_any_element()
    }

    pub(super) fn clock_typed(
        &mut self,
        field: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.time.picker.is_none() {
            return;
        }
        let typed = self.time.clock[field]
            .read(cx)
            .value()
            .trim()
            .parse::<i32>();
        let Ok(typed) = typed else { return };
        let value = typed.clamp(0, if field == 0 { 23 } else { 59 });
        let format = self.format(cx);
        let held = self.value_parts(format, cx);
        if held.is_some_and(|p| [p.hour, p.minute, p.second][field] == value) {
            return;
        }
        self.choose(
            |p| *[&mut p.hour, &mut p.minute, &mut p.second][field] = value,
            window,
            cx,
        );
    }

    /// Writes the value's time into the inputs; one being typed in keeps its text.
    pub(super) fn sync_clock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.format(cx);
        let held = self.value_parts(format, cx);
        let Some(parts) = held.or_else(|| now_parts(self.time.zone, cx)) else {
            return;
        };
        for (input, value) in
            self.time
                .clock
                .clone()
                .into_iter()
                .zip([parts.hour, parts.minute, parts.second])
        {
            let state = input.read(cx);
            let typing = state.focus_handle(cx).is_focused(window);
            if !typing && state.value().parse::<i32>() != Ok(value) {
                input.update(cx, |input, cx| {
                    input.set_value(format!("{value:02}"), window, cx);
                });
            }
        }
    }

    fn time_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let panel = cx.entity().downgrade();
        let now = action_button("datetime-picker-now")
            .label(say(common::NOW_STATUS, cx))
            .variant(ButtonVariant::Ghost)
            .on_press(move |window, cx| {
                panel
                    .update(cx, |panel, cx| panel.choose_now(window, cx))
                    .ok();
            });
        let fields = [
            ("datetime-picker-hour", studio::DATE_TIME_PICKER_HOUR_LABEL),
            (
                "datetime-picker-minute",
                studio::DATE_TIME_PICKER_MINUTE_LABEL,
            ),
            (
                "datetime-picker-second",
                studio::DATE_TIME_PICKER_SECOND_LABEL,
            ),
        ];
        let mut row = div().flex().items_center().gap_1();
        for ((testid, label), input) in fields.into_iter().zip(&self.time.clock) {
            let field = form_input(testid, input).label(say(label, cx));
            row = row.child(div().w(px(44.0)).child(field));
        }
        row.child(now).into_any_element()
    }
}

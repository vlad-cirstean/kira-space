//! The date and time calendar: days, months and years, with a time row under them. A host keeps
//! what `Calendar::open` gives while its popover is open and states the instant at each draw.
//!
//! Not built on gpui-base `Calendar`/`CalendarState`, nor on gpui-component `DatePickerState`,
//! which draws through them. The web's `DateTimePicker` needs what no hook of theirs changes:
//!
//! - Six weeks in every month: `days_in_month` draws only the weeks the month touches, with no
//!   week-count option.
//! - Previous and next page the year in the month view: the header disables both there.
//! - Sixteen years a page, aligned to a multiple of 16: `apply_year_range` chunks by a fixed 20.
//! - One header label cycling days, months, years: the header has separate month and year toggles,
//!   and `item()` restyles each but cannot merge them.
//!
//! The cell marks are no obstacle: `item()` may wrap a cell, and its state gives in-month and
//! selected.

use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, Pixels, Point,
    Render, SharedString, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::celleditor::{self as cells, DateParts, Zone};
use kira_ui::Fit;
use kira_ui::column;
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::forms::form_input;
use kira_ui::overlay::tooltip_card;
use kira_ui::{Space, Width, row};
use kira_ui::{mark, text};

use crate::view::say;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Days,
    Months,
    Years,
}

/// The instant picked, in epoch milliseconds.
struct Picked(i64);

pub(crate) struct Calendar {
    zone: Zone,
    value: Option<i64>,
    mode: Mode,
    /// The month browsed to, until the value moves to another one.
    view: Option<(i32, i32)>,
    /// The value's month at the last draw.
    seen: Option<(i32, i32)>,
    /// Held by the body, so Escape reaches it after a pressed cell is gone.
    calendar: FocusHandle,
    /// Hour, minute and second.
    clock: [Entity<InputState>; 3],
    _typed: Vec<Subscription>,
}

impl EventEmitter<Picked> for Calendar {}

const MONTHS_PER_ROW: usize = 3;
const YEARS_PER_ROW: usize = 4;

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

/// An open calendar: where it opens, its view, and the subscription that hears its picks.
pub(crate) type Opened = (Point<Pixels>, Entity<Calendar>, Subscription);

impl Calendar {
    /// A calendar at the pointer; `on_pick` gets each picked instant.
    pub(crate) fn open<V: 'static>(
        window: &mut Window,
        cx: &mut Context<V>,
        on_pick: impl Fn(&mut V, i64, &mut Window, &mut Context<V>) + 'static,
    ) -> Opened {
        let view = cx.new(|cx| Self::new(window, cx));
        let picked = cx.subscribe_in(&view, window, move |host, _, event: &Picked, window, cx| {
            on_pick(host, event.0, window, cx);
        });
        (window.mouse_position(), view, picked)
    }

    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let clock: [Entity<InputState>; 3] =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let typed = (0..clock.len())
            .map(|field| {
                cx.subscribe_in(&clock[field], window, move |this, _, event, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.clock_typed(field, cx);
                    }
                })
            })
            .collect();
        Self {
            zone: Zone::Local,
            value: None,
            mode: Mode::Days,
            view: None,
            seen: None,
            calendar: cx.focus_handle(),
            clock,
            _typed: typed,
        }
    }

    /// What the host's value is now; `None` while it states no instant.
    pub(crate) fn show(&mut self, value: Option<i64>, zone: Zone, cx: &mut Context<Self>) {
        if (self.value, self.zone) != (value, zone) {
            (self.value, self.zone) = (value, zone);
            cx.notify();
        }
    }

    fn value_parts(&self, cx: &gpui::App) -> Option<DateParts> {
        cells::date_parts(self.value?, self.zone, &Clock::zone(cx))
    }

    fn pick(&mut self, ms: i64, cx: &mut Context<Self>) {
        self.value = Some(ms);
        cx.emit(Picked(ms));
        cx.notify();
    }

    /// Writes the picked fields over the value's own.
    fn choose(&mut self, change: impl FnOnce(&mut DateParts), cx: &mut Context<Self>) {
        let Some(mut parts) = self.value_parts(cx).or_else(|| now_parts(self.zone, cx)) else {
            return;
        };
        change(&mut parts);
        if let Some(ms) = cells::instant_of(parts, self.zone, &Clock::zone(cx)) {
            self.pick(ms, cx);
        }
    }

    /// The instant of the clock, milliseconds and all.
    fn choose_now(&mut self, cx: &mut Context<Self>) {
        let now = Clock::now(cx).as_millisecond();
        self.pick(now, cx);
    }

    fn cell(
        &self,
        testid: &'static str,
        label: impl Into<SharedString>,
        flags: (Option<bool>, bool),
        press: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picker = cx.entity().downgrade();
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
                picker.update(cx, |this, cx| press(this, window, cx)).ok();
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
        window.focus(&self.calendar, cx);
        self.view = Some(view);
        self.mode = mode;
        cx.notify();
    }

    fn body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.value_parts(cx);
        let value_month = selected.map(|parts| (parts.year, parts.month));
        if self.seen != value_month {
            (self.seen, self.view, self.mode) = (value_month, None, Mode::Days);
        }
        let Some(anchor) = selected.or_else(|| now_parts(self.zone, cx)) else {
            return div().into_any_element();
        };
        let (year, month) = self.view.unwrap_or((anchor.year, anchor.month));
        let block = year.div_euclid(16) * 16;
        let month_name =
            |m: i32, cx: &gpui::App| say(MONTHS[usize::try_from(m - 1).unwrap_or(0)].0, cx);
        let (label, previous, next) = match self.mode {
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
        let mode = self.mode;
        let moved = move |by: i32| match mode {
            Mode::Days => {
                let at = year * 12 + month - 1 + by;
                (at.div_euclid(12), at.rem_euclid(12) + 1)
            }
            Mode::Months => (year + by, month),
            Mode::Years => (year + 16 * by, month),
        };
        let picker = cx.entity().downgrade();
        let arrow = |testid: &'static str, glyph: &'static str, tip: Message, by: i32| {
            let picker = picker.clone();
            action_button(testid)
                .icon(glyph)
                .variant(ButtonVariant::Toolbar)
                .name(say(tip, cx))
                .tooltip(tooltip_card(say(tip, cx)))
                .on_press(move |window, cx| {
                    picker
                        .update(cx, |this, cx| this.show_month(moved(by), mode, window, cx))
                        .ok();
                })
        };
        let cycle = match mode {
            Mode::Days => Mode::Months,
            Mode::Months => Mode::Years,
            Mode::Years => Mode::Days,
        };
        let head = row(Space::S0)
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
                        let picker = picker.clone();
                        move |window, cx| {
                            picker
                                .update(cx, |this, cx| {
                                    this.show_month((year, month), cycle, window, cx);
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
                    grid = grid.child(
                        div()
                            .w(gpui::relative(1.0 / WEEKDAYS.len() as f32))
                            .child(text(say(day, cx))),
                    );
                }
                for cell in cells::day_cells(year, month) {
                    let chosen = selected.is_some_and(|s| {
                        (s.year, s.month, s.day) == (cell.year, cell.month, cell.day)
                    });
                    let button = self.cell(
                        "datetime-picker-day",
                        cell.day.to_string(),
                        (Some(cell.in_month), chosen),
                        move |this, _, cx| {
                            this.choose(
                                |p| (p.year, p.month, p.day) = (cell.year, cell.month, cell.day),
                                cx,
                            );
                        },
                        cx,
                    );
                    grid = grid.child(
                        div()
                            .w(gpui::relative(1.0 / WEEKDAYS.len() as f32))
                            .child(button),
                    );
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
                        move |this, window, cx| {
                            this.show_month((year, number), Mode::Days, window, cx);
                        },
                        cx,
                    );
                    grid = grid.child(
                        div()
                            .w(gpui::relative(1.0 / MONTHS_PER_ROW as f32))
                            .child(button),
                    );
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
                        move |this, window, cx| {
                            this.show_month((number, month), Mode::Months, window, cx);
                        },
                        cx,
                    );
                    grid = grid.child(
                        div()
                            .w(gpui::relative(1.0 / YEARS_PER_ROW as f32))
                            .child(button),
                    );
                }
                grid
            }
        };
        let body = column(Space::S2)
            .track_focus(&self.calendar)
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

    fn clock_typed(&mut self, field: usize, cx: &mut Context<Self>) {
        let typed = self.clock[field].read(cx).value().trim().parse::<i32>();
        let Ok(typed) = typed else { return };
        let value = typed.clamp(0, if field == 0 { 23 } else { 59 });
        let held = self.value_parts(cx);
        if held.is_some_and(|p| [p.hour, p.minute, p.second][field] == value) {
            return;
        }
        self.choose(
            |p| *[&mut p.hour, &mut p.minute, &mut p.second][field] = value,
            cx,
        );
    }

    /// Writes the value's time into the inputs; one being typed in keeps its text.
    fn sync_clock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.value_parts(cx);
        let Some(parts) = held.or_else(|| now_parts(self.zone, cx)) else {
            return;
        };
        for (input, value) in
            self.clock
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
        let picker = cx.entity().downgrade();
        let now = action_button("datetime-picker-now")
            .label(say(common::NOW_STATUS, cx))
            .variant(ButtonVariant::Ghost)
            .on_press(move |_, cx| {
                picker.update(cx, |this, cx| this.choose_now(cx)).ok();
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
        let mut row = row(Space::S2);
        for ((testid, label), input) in fields.into_iter().zip(&self.clock) {
            let field = form_input(testid, input).label(say(label, cx));
            row = row.child(field.fit(Fit::Wide(Width::W11)));
        }
        row.child(now).into_any_element()
    }
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_clock(window, cx);
        self.body(cx)
    }
}

//! The pane under a timestamp value: its readings, and a field and calendar that re-encode it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, Entity, Pixels, Point, SharedString, Window, div, px,
};
use gpui_component::input::InputState;
use kira_core::clock::Clock;
use kira_i18n::Arg;
use kira_i18n::Translator;
use kira_i18n::format::relative;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::celleditor::{self as cells, CellFormat, Shape, ShapeKind, Zone};
use kira_ui::column;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::forms::{ToggleItem, ToggleSize, ToggleVariant, form_input, single_pick};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::{Draft, point_popover, tooltip_card, tooltip_of};
use kira_ui::scale::TIMESTAMP_FIELD_W;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Space, Width, row};
use kira_ui::{mark, text};

use super::CellPanel;
use crate::calendar::{Calendar, Opened};
use crate::view::{say, say_with};

pub(super) struct Time {
    pub(super) zone: Zone,
    pub(super) field: Entity<InputState>,
    /// The document, format and zone the field text was written from.
    synced: Option<(String, CellFormat, Zone)>,
    /// The spelling of the value the field was written from: typing re-encodes in it.
    shape: Option<Shape>,
    /// The open calendar, where it opened.
    pub(super) picker: Option<Opened>,
    /// The live box of the button that toggles the calendar.
    button: Rc<Cell<Bounds<Pixels>>>,
}

impl Time {
    pub(super) fn new(window: &mut Window, cx: &mut Context<CellPanel>) -> Self {
        Self {
            zone: Zone::Local,
            field: cx.new(|cx| InputState::new(window, cx)),
            synced: None,
            shape: None,
            picker: None,
            button: Rc::default(),
        }
    }

    /// The field is rewritten at the next sync, whatever it holds.
    pub(super) fn stale(&mut self) {
        self.synced = None;
    }
}

fn plain(format: CellFormat) -> Shape {
    Shape::plain(match format {
        CellFormat::EpochSeconds => ShapeKind::EpochSeconds,
        CellFormat::EpochMillis => ShapeKind::EpochMillis,
        _ => ShapeKind::Iso8601,
    })
}

impl CellPanel {
    pub(super) fn sync_time(
        &mut self,
        format: CellFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = (self.buffer.doc.clone(), format, self.time.zone);
        if self.time.synced.as_ref() == Some(&key) {
            return;
        }
        self.time.synced = Some(key);
        let local = Clock::zone(cx);
        let parsed = cells::parse_timestamp(format, &self.buffer.doc);
        self.time.shape = parsed.as_ref().map(|(_, shape)| shape.clone());
        let shown = parsed
            .and_then(|(ms, shape)| {
                cells::to_editable(ms, self.time.zone, &local, shape.fraction.len())
            })
            .unwrap_or_default();
        self.time
            .field
            .update(cx, |field, cx| field.set_value(shown, window, cx));
    }

    /// Re-encodes the instant `ms` in the spelling the value used.
    pub(super) fn set_instant(
        &mut self,
        format: CellFormat,
        ms: i64,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let shape = self.time.shape.clone().unwrap_or_else(|| plain(format));
        cx.notify();
        cells::encode_timestamp(&shape, ms)
    }

    pub(super) fn time_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.format(cx);
        if !format.is_timestamp() || !self.editable() {
            return;
        }
        let typed = self.time.field.read(cx).value().to_string();
        let local = Clock::zone(cx);
        let Some(ms) = cells::from_editable(&typed, self.time.zone, &local) else {
            return;
        };
        let Some(doc) = self.set_instant(format, ms, cx) else {
            return;
        };
        if doc == self.buffer.doc {
            return;
        }
        // The field is the source: it keeps what was typed.
        self.time.synced = Some((doc.clone(), format, self.time.zone));
        self.write(doc, window, cx);
    }

    /// A value picked in the calendar, re-encoded in the value's spelling.
    fn calendar_picked(&mut self, ms: i64, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.format(cx);
        if let Some(doc) = self.set_instant(format, ms, cx) {
            self.time.stale();
            self.write(doc, window, cx);
        }
    }

    fn open_picker(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.time.picker = Some(Calendar::open(at, window, cx, Self::calendar_picked));
        cx.notify();
    }

    pub(super) fn timestamp_pane(
        &mut self,
        format: CellFormat,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let local = Clock::zone(cx);
        let parsed = cells::parse_timestamp(format, &self.buffer.doc);
        let mut readings = row(Space::S2);
        match parsed.as_ref().map(|(ms, _)| *ms) {
            Some(ms) => {
                let translator = Translator::new(Clock::locale(cx).clone());
                let now = Clock::now(cx).as_millisecond();
                let lines = [
                    ("cell-editor-timestamp-local", cells::local_text(ms, &local)),
                    ("cell-editor-timestamp-utc", cells::utc_text(ms)),
                    (
                        "cell-editor-timestamp-relative",
                        Some(relative(&translator, ms, now)),
                    ),
                ];
                for (at, (testid, line)) in lines.into_iter().enumerate() {
                    if at > 0 {
                        readings = readings.child(text("\u{b7}"));
                    }
                    readings = readings.child(mark(testid, text(line.unwrap_or_default())));
                }
            }
            None => {
                let name = say(format.label(), cx);
                let args = [("format", Arg::from(name.as_ref()))];
                let message = say_with(studio::CELL_EDITOR_TIMESTAMP_UNPARSEABLE_STATUS, &args, cx);
                readings = readings.child(mark("cell-editor-timestamp-unparseable", text(message)));
            }
        }
        let card = mark(
            "cell-editor-timestamp",
            div().child(alert(AlertVariant::Info).icon("clock").child(readings)),
        );
        let panel = cx.entity().downgrade();
        let zones = vec![
            ToggleItem {
                value: "local".into(),
                label: say(common::LOCAL_LABEL, cx),
                icon: None,
            },
            ToggleItem {
                value: "utc".into(),
                label: say(studio::CELL_EDITOR_TIMESTAMP_ZONE_UTC_LABEL, cx),
                icon: None,
            },
        ];
        let selected: SharedString = match self.time.zone {
            Zone::Local => "local".into(),
            Zone::Utc => "utc".into(),
        };
        let pick = {
            let panel = panel.clone();
            move |value: SharedString, window: &mut Window, cx: &mut App| {
                let zone = if value == "utc" {
                    Zone::Utc
                } else {
                    Zone::Local
                };
                panel
                    .update(cx, |panel, cx| {
                        panel.time.zone = zone;
                        panel.sync(window, cx);
                        cx.notify();
                    })
                    .ok();
            }
        };
        let zone = single_pick("cell-editor-timestamp-zone", zones, selected, pick)
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::Kira);
        let editable = self.editable();
        let field = form_input("cell-editor-timestamp-field", &self.time.field)
            .label(say(studio::CELL_EDITOR_TIMESTAMP_FIELD_LABEL, cx))
            .disabled(!editable);
        let pattern = [("format", Arg::from("YYYY-MM-DD HH:mm:ss"))];
        let help = say_with(studio::CELL_EDITOR_TIMESTAMP_FIELD_TOOLTIP, &pattern, cx);
        let calendar = action_button("cell-editor-timestamp-calendar")
            .icon("calendar")
            .variant(ButtonVariant::Toolbar)
            .name(say(studio::COMMON_PICK_DATE_TIME_TOOLTIP, cx))
            .tooltip(tooltip_card(say(studio::COMMON_PICK_DATE_TIME_TOOLTIP, cx)))
            .disabled(!editable)
            .bounds_into(self.time.button.clone())
            .on_press_at({
                let panel = panel.clone();
                move |drawn, window, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            panel.open_picker(drawn.bottom_left(), window, cx);
                        })
                        .ok();
                }
            });
        let row = row(Space::S2)
            .flex_none()
            .child(zone)
            .child(
                div()
                    .id("cell-editor-timestamp-field-wrap")
                    .w(px(TIMESTAMP_FIELD_W))
                    .delayed_tooltip(tooltip_of(tooltip_card(help)))
                    .child(field),
            )
            .child(calendar);
        let popover = self.time.picker.as_ref().map(|(at, picker, _)| {
            let value = parsed.as_ref().map(|(ms, _)| *ms);
            let zone = self.time.zone;
            picker.update(cx, |picker, cx| picker.show(value, zone, cx));
            point_popover("cell-editor-timestamp-calendar-popover", *at)
                // The field in reach is the pane's; a pick here applies at once.
                .draft(Draft::Commits)
                .toggle(self.time.button.clone())
                .child(div().wide(Width::W56).child(picker.clone()))
                .on_close(move |window, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            panel.time.picker = None;
                            // Back in the editing area, so leaving it stages the pick.
                            window.focus(&panel.body, cx);
                            cx.notify();
                        })
                        .ok();
                })
        });
        mark(
            "cell-editor-timestamp-pane",
            column(Space::S2)
                .flex_none()
                .pad_x(Space::S4)
                .child(card)
                .child(row)
                .children(popover),
        )
        .into_any_element()
    }
}

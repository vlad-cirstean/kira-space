//! The Schedule tab: when, where and how a run starts.

use kira_ui::Fit;
use kira_ui::controls::{CardVariant, card, hint, muted, picker_trigger};
use kira_ui::forms::{InputSize, field, form_checkbox};
use kira_ui::layout::{column, row};
use kira_ui::scale::{Space, Width};
use std::time::Duration;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, Pixels, Point, Styled as _, Window, div,
};
use kira_core::clock::{Clock, time_zones};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::picker_labels;
use kira_core::text::t;
use kira_core::view::PRODUCT;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_i18n::{Arg, format};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::ButtonSize;
use kira_ui::forms::form_input;
use kira_ui::mark::{mark, text};
use kira_ui::picker::PickerOption;
use kira_ui::timer::Debounce;
use kira_wire::Json;
use kira_wire::bridge as b;
use kira_wire::scriptruns::NextFiresArgs;

use super::ade::search_picker;
use super::file_dialog::FileDialog;
use super::form_parts::BoxHost as _;
use super::form_parts::error_line;
use super::run_model::{at, cron_error, flag_at, is_smart, list_at, one_or_many, text_at};

const PREVIEW_DELAY: Duration = Duration::from_millis(250);

/// The next fire times of the typed cron, or why it is refused.
pub(super) struct Fires {
    /// The cron and zone last asked about.
    asked: (String, String),
    times: Vec<i64>,
    pub(super) error: Option<String>,
    delay: Debounce<FileDialog>,
}

impl Default for Fires {
    fn default() -> Self {
        Self {
            asked: Default::default(),
            times: Vec::new(),
            error: None,
            delay: Debounce::new(PREVIEW_DELAY),
        }
    }
}

const PRESETS: [&str; 5] = [
    "*/15 * * * *",
    "0 * * * *",
    "0 9 * * *",
    "0 9 * * 1-5",
    "0 9 * * 1",
];

fn preset_label(cron: &str, cx: &Context<FileDialog>) -> String {
    let at = [("time", "09:00".into())];
    match cron {
        "*/15 * * * *" => t(
            cx,
            msg::SCHEDULE_EVERY_MINUTES_OPTION,
            &[("count", Arg::Count(15))],
        ),
        "0 * * * *" => t(cx, msg::SCHEDULE_EVERY_HOUR_OPTION, &[]),
        "0 9 * * *" => t(cx, msg::SCHEDULE_EVERY_DAY_OPTION, &at),
        "0 9 * * 1-5" => t(cx, msg::SCHEDULE_WEEKDAYS_OPTION, &at),
        _ => t(cx, msg::SCHEDULE_MONDAYS_OPTION, &at),
    }
}

impl FileDialog {
    fn ask_fires(&mut self, cx: &mut Context<Self>) {
        let (cron, zone) = self.fires.asked.clone();
        if cron.trim().is_empty() {
            return;
        }
        let args = NextFiresArgs {
            cron: cron.clone(),
            timezone: zone.clone(),
            count: 3,
        };
        let call = client::call(b::SCRIPT_RUNS_SERVICE_NEXT_FIRES, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if this.fires.asked != (cron, zone) {
                    return;
                }
                match result {
                    Ok(times) => {
                        this.fires.times = times;
                        this.fires.error = None;
                    }
                    Err(error) => {
                        this.fires.times = Vec::new();
                        this.fires.error = Some(error_text(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn preset_menu(&self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let items = PRESETS
            .iter()
            .map(|&cron| {
                let weak = weak.clone();
                MenuItem::action(
                    Entry::new(cron, preset_label(cron, cx), "calendar"),
                    None,
                    false,
                    move |cx| {
                        let weak = weak.clone();
                        cx.defer(move |cx| {
                            weak.update(cx, |this, cx| {
                                let cron = Json::String(cron.to_owned());
                                this.set(&["schedule", "cron"], Some(cron), cx);
                            })
                            .ok();
                        });
                    },
                )
            })
            .collect();
        open_menu(window, at, items, cx);
    }

    fn set_schedule_on(&mut self, on: bool, cx: &mut Context<Self>) {
        let value = on.then(|| {
            serde_json::json!({
                "cron": PRESETS[2],
                "timezone": Clock::zone_name(cx),
                "enabled": true,
                "confirm": true,
            })
        });
        self.set(&["schedule"], value, cx);
    }

    fn zone_picker(&self, zone: &str, cx: &mut Context<Self>) -> AnyElement {
        let options = std::rc::Rc::new(
            time_zones()
                .into_iter()
                .map(|z| PickerOption::new(z.clone(), z))
                .collect::<Vec<_>>(),
        );
        let search = t(cx, msg::SCHEDULE_FIND_TIMEZONE_PLACEHOLDER, &[]);
        let empty = t(cx, msg::SCHEDULE_NO_TIMEZONE_EMPTY, &[]);
        let weak = cx.weak_entity();
        search_picker(
            ["schedule-timezone", "schedule-zone"],
            zone.to_owned(),
            options,
            picker_labels(cx),
            [search.into(), empty.into()],
            move |value, cx| {
                weak.update(cx, |this, cx| {
                    this.set(&["schedule", "timezone"], Some(Json::String(value)), cx);
                })
                .ok();
            },
        )
        .size(InputSize::KiraLg)
        .spread()
        .into_any_element()
    }

    /// A schedule never holds a secret, so a required unsaved one forces asking.
    fn ask_locked(&self, cx: &Context<Self>) -> bool {
        let id = self.view(cx).map(|v| v.id.clone()).unwrap_or_default();
        let saved = self
            .store
            .read(cx)
            .script(&id, cx)
            .map(|s| s.saved_secrets.clone())
            .unwrap_or_default();
        list_at(&self.form.model, &["params"]).iter().any(|p| {
            let name = text_at(p, &["name"]);
            flag_at(p, &["secret"])
                && flag_at(p, &["required"])
                && !saved.contains(&name)
                && !matches!(self.secrets.get(&name), Some(Some(_)))
        })
    }

    /// The values a scheduled run takes, the file's defaults until set.
    fn schedule_params(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let params = list_at(&self.form.model, &["params"]).to_vec();
        let mut out = Vec::new();
        for p in params.iter().filter(|p| !flag_at(p, &["secret"])) {
            let name = text_at(p, &["name"]);
            if name.is_empty() {
                continue;
            }
            let held = at(&self.form.model, &["schedule", "params"])
                .and_then(|m| m.as_object())
                .and_then(|m| m.get(&name));
            let value = one_or_many(held.or_else(|| p.as_object().and_then(|m| m.get("default"))))
                .join(", ");
            let testid = format!("run-param-input-{name}");
            let many = text_at(p, &["type"]) == "multiselect";
            let key = name.clone();
            let state = self.line(
                &testid,
                &value,
                Box::new(move |this, next, cx| {
                    let next = if next.is_empty() {
                        None
                    } else if many {
                        Some(Json::Array(
                            next.split(',')
                                .map(|v| Json::String(v.trim().to_owned()))
                                .collect(),
                        ))
                    } else {
                        Some(Json::String(next))
                    };
                    this.set(&["schedule", "params", key.as_str()], next, cx);
                }),
                window,
                cx,
            );
            out.push(
                field(name)
                    .child(form_input(testid, &state))
                    .into_any_element(),
            );
        }
        out
    }

    pub(super) fn schedule_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = at(&self.form.model, &["schedule"]).is_some_and(Json::is_object);
        let mut out = column(Space::S5).child(Self::check(
            "script-schedule",
            t(cx, msg::SCHEDULE_ENABLE_LABEL, &[]),
            on,
            false,
            |this, on, cx| this.set_schedule_on(on, cx),
            cx,
        ));
        if !on {
            return out.into_any_element();
        }
        let cron = text_at(&self.form.model, &["schedule", "cron"]);
        let zone = text_at(&self.form.model, &["schedule", "timezone"]);
        if self.fires.asked != (cron.clone(), zone.clone()) {
            self.fires.asked = (cron, zone.clone());
            self.fires.delay.call(cx, Self::ask_fires);
        }
        let mut fields = column(Space::S5).p(Space::S5.px());
        let weak = cx.weak_entity();
        let presets = picker_trigger(
            "schedule-preset",
            div().child(text(t(cx, msg::SCHEDULE_PRESETS_OPTION, &[]))),
        )
        .size(ButtonSize::KiraLg)
        .on_press_at(move |drawn, window, cx| {
            weak.update(cx, |this, cx| {
                this.preset_menu(drawn.bottom_left(), window, cx);
            })
            .ok();
        });
        let input = self
            .example_line(
                "schedule-cron",
                &["schedule", "cron"],
                msg::SCHEDULE_CRON_EXAMPLE_EXAMPLE,
                window,
                cx,
            )
            .font_data()
            .fit(Fit::Grow);
        let mut repeat = field(t(cx, msg::SCHEDULE_REPEAT_LABEL, &[]))
            .child(row(Space::S3).child(input).child(presets));
        if let Some(error) = &self.fires.error {
            repeat = repeat.error_at("schedule-cron-error", error.clone());
        } else if !self.fires.times.is_empty() {
            let times = self
                .fires
                .times
                .iter()
                .filter_map(|&ms| format::zoned_weekday_clock(Clock::locale(cx), ms, &zone))
                .collect::<Vec<_>>()
                .join(", ");
            repeat = repeat.child(mark(
                "schedule-next",
                hint(t(cx, msg::SCHEDULE_NEXT_LABEL, &[("times", times.into())])),
            ));
        } else {
            repeat = repeat.description(t(cx, msg::SCHEDULE_CRON_HINT_HINT, &[]));
        }
        fields = fields.child(repeat).child(
            field(t(cx, msg::SCHEDULE_TIMEZONE_LABEL, &[])).child(self.zone_picker(&zone, cx)),
        );
        fields = fields.child(Self::check(
            "schedule-enabled",
            t(cx, msg::SCHEDULE_ENABLED_LABEL, &[]),
            flag_at(&self.form.model, &["schedule", "enabled"]),
            false,
            |this, on, cx| this.set(&["schedule", "enabled"], Some(Json::Bool(on)), cx),
            cx,
        ));
        let locked = self.ask_locked(cx);
        let confirm = flag_at(&self.form.model, &["schedule", "confirm"]);
        if locked && !confirm {
            self.set(&["schedule", "confirm"], Some(Json::Bool(true)), cx);
        }
        let why = if locked {
            msg::SCHEDULE_ASK_LOCKED_HINT
        } else if confirm {
            msg::SCHEDULE_ASK_EACH_HINT
        } else {
            msg::SCHEDULE_QUIET_WHY_HINT
        };
        let quiet = cx.weak_entity();
        fields = fields.child(
            form_checkbox("schedule-quiet", t(cx, msg::SCHEDULE_QUIET_LABEL, &[]))
                .field_label()
                .checked(!confirm)
                .disabled(locked)
                .description("schedule-quiet-why", t(cx, why, &[]))
                .on_change(move |on, _, cx| {
                    quiet
                        .update(cx, |this, cx| {
                            this.set(&["schedule", "confirm"], Some(Json::Bool(!on)), cx);
                        })
                        .ok();
                }),
        );
        if !is_smart(&self.form.model) {
            let timeout = self
                .example_line(
                    "schedule-timeout",
                    &["schedule", "timeout"],
                    msg::SCHEDULE_TIMEOUT_EXAMPLE_EXAMPLE,
                    window,
                    cx,
                )
                .font_data()
                .fit(Fit::Wide(Width::W24));
            fields = fields.child(
                field(t(cx, common::FIELD_TIMEOUT_LABEL, &[]))
                    .child(timeout)
                    .description(t(cx, msg::SCHEDULE_TIMEOUT_RANGE_HINT, &[])),
            );
        }
        for param in self.schedule_params(window, cx) {
            fields = fields.child(param);
        }
        let note = t(cx, msg::SCHEDULE_NOTE_HINT, &[("app", PRODUCT.into())]);
        fields = fields.child(mark("schedule-note", muted(note)));
        out = out.child(card(CardVariant::Section).child(mark("schedule-fields", fields)));
        if let Some(error) = cron_error(&self.form.model, cx) {
            out = out.child(error_line("script-dialog-cron-error", error));
        }
        out.into_any_element()
    }
}

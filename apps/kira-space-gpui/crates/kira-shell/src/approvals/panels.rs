//! The values a request card asks the person to type.

use std::collections::HashSet;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::approvals::ApprovalsView;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, disclosure};
use kira_ui::forms::secret_input;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;

use super::kinds::{Input, manage_kept};

/// The advance of one monospaced character at the panel's text size.
const MONO_ADVANCE: f32 = 8.4;
/// A longer name breaks inside its column.
const NAME_MAX: f32 = 192.0;

struct Typed {
    name: String,
    stored: bool,
    input: Entity<InputState>,
    /// Spaces only is no value: the field is marked instead of showing an error.
    blank: bool,
}

/// The secrets the agent asked for. Typed values live in the approvals view until sent.
pub(super) struct InputsPanel {
    item: String,
    view: Entity<ApprovalsView>,
    fields: Vec<Typed>,
    keep_minutes: i64,
    replacing: bool,
    shown: HashSet<String>,
    _subscriptions: Vec<Subscription>,
}

impl InputsPanel {
    pub(super) fn new(
        item: &str,
        inputs: &[Input],
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Entity<Self>> {
        let wanted: Vec<&Input> = inputs
            .iter()
            .filter(|i| i.state == "needed" || i.state == "stored")
            .collect();
        if wanted.is_empty() {
            return None;
        }
        let keep_minutes = inputs.first().and_then(|i| i.keep_minutes).unwrap_or(60);
        let states: Vec<(String, bool, Entity<InputState>)> = wanted
            .iter()
            .map(|i| {
                let stored = i.state == "stored";
                let hint = if stored {
                    t(cx, studio::KEPT_INPUT_REPLACE_PLACEHOLDER, &[])
                } else {
                    t(cx, common::REQUIRED_LABEL, &[])
                };
                let input = cx.new(|cx| {
                    let mut state = InputState::new(window, cx);
                    state.set_placeholder(hint, window, cx);
                    state
                });
                (i.name.clone(), stored, input)
            })
            .collect();
        let (item, view) = (item.to_owned(), view.clone());
        Some(cx.new(|cx| {
            // An answered card drops the typed values, so the inputs drop their text.
            let settled = cx.observe_in(&view, window, |panel: &mut Self, view, window, cx| {
                for field in &panel.fields {
                    let held = view.read(cx).has_input(&panel.item, &field.name);
                    if !held && !field.input.read(cx).value().trim().is_empty() {
                        field
                            .input
                            .update(cx, |input, cx| input.set_value("", window, cx));
                    }
                }
            });
            let subscriptions = states
                .iter()
                .map(|(name, _, input)| {
                    let name = name.clone();
                    cx.subscribe(input, move |panel: &mut Self, input, event, cx| {
                        if matches!(event, InputEvent::Change) {
                            let typed = input.read(cx).value().to_string();
                            panel.typed(&name, typed, cx);
                        }
                    })
                })
                .chain([settled])
                .collect();
            let fields = states
                .into_iter()
                .map(|(name, stored, input)| Typed {
                    name,
                    stored,
                    input,
                    blank: false,
                })
                .collect();
            Self {
                item,
                view,
                fields,
                keep_minutes,
                replacing: false,
                shown: HashSet::new(),
                _subscriptions: subscriptions,
            }
        }))
    }

    fn typed(&mut self, name: &str, value: String, cx: &mut Context<Self>) {
        if let Some(field) = self.fields.iter_mut().find(|f| f.name == name) {
            field.blank = !value.is_empty() && value.trim().is_empty();
        }
        self.view.update(cx, |view, cx| {
            view.set_input(&self.item, name, value);
            cx.notify();
        });
        cx.notify();
    }

    /// One label column, as wide as the longest name in the monospaced face.
    fn label_width(&self) -> f32 {
        let longest = self.fields.iter().map(|f| f.name.chars().count()).max();
        longest.map_or(0.0, |chars| (chars as f32 * MONO_ADVANCE).min(NAME_MAX))
    }

    fn row(&self, field: &Typed, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (panel, name) = (cx.weak_entity(), field.name.clone());
        let input = secret_input(
            format!("api-input-{}", field.name),
            &field.input,
            t(cx, common::SECRET_SHOW_LABEL, &[]),
        )
        .visible(self.shown.contains(&field.name))
        .invalid(field.blank)
        .on_toggle(move |_, cx| {
            panel
                .update(cx, |panel, cx| {
                    if !panel.shown.remove(&name) {
                        panel.shown.insert(name.clone());
                    }
                    cx.notify();
                })
                .ok();
        });
        let row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .child(mark(
                "field-label",
                div()
                    .flex_none()
                    .w(px(self.label_width()))
                    .overflow_hidden()
                    .font_family("JetBrains Mono")
                    .child(text(field.name.clone())),
            ))
            .child(div().flex_1().min_w_0().child(input));
        mark(format!("api-approval-input-{}", field.name), row)
    }
}

impl Render for InputsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div().flex().flex_col().gap(px(lengths::S_3));
        for field in self.fields.iter().filter(|f| !f.stored) {
            body = body.child(self.row(field, cx));
        }
        let stored = self.fields.iter().filter(|f| f.stored).count();
        if stored > 0 {
            let count = [("count", kira_i18n::Arg::Count(stored as i64))];
            let panel = cx.weak_entity();
            let mut replace = disclosure("api-approval-input-replace-toggle")
                .label(t(cx, studio::KEPT_INPUT_REPLACE_LABEL, &count))
                .meta(true)
                .open(self.replacing)
                .on_toggle(move |open, _, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            panel.replacing = open;
                            cx.notify();
                        })
                        .ok();
                });
            if self.replacing {
                let rows: Vec<_> = self
                    .fields
                    .iter()
                    .filter(|f| f.stored)
                    .map(|field| self.row(field, cx))
                    .collect();
                let content = div().flex().flex_col().gap(px(lengths::S_3)).children(rows);
                replace = replace.child(
                    mark("api-approval-stored-inputs", content).data("slot", "collapsible-content"),
                );
            }
            body = body.child(mark("api-approval-input-replace", div().child(replace)));
        }
        let minutes = [("minutes", kira_i18n::Arg::Count(self.keep_minutes))];
        let kept = action_button("api-approval-inputs-kept-for")
            .label(t(cx, studio::KEPT_INPUT_KEPT_FOR_LABEL, &minutes))
            .variant(ButtonVariant::LinkMeta)
            .size(ButtonSize::Status)
            .on_press(manage_kept);
        mark("api-approval-inputs", body.child(div().flex().child(kept)))
    }
}

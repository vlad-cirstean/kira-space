//! What a request card asks and shows beside the request: values the agent wants typed, and the
//! temporary variables it reads.

use std::collections::HashSet;

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::approvals::ApprovalsView;
use kira_core::clock::Clock;
use kira_core::log;
use kira_core::text::t;
use kira_i18n::Translator;
use kira_i18n::format::{clock_time, compact_duration, relative};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, disclosure,
};
use kira_ui::forms::secret_input;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::{tooltip_card, tooltip_of};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{KEPT_VARS_SERVICE_CLEAR, KeptClearArgs};

use super::kinds::{Input, KeptUse};
use crate::settings::settings_dialog;

const NAME: f32 = 192.0;

/// The settings section that lists every temporary variable.
fn manage(view: &Entity<ApprovalsView>, cx: &mut App) {
    let key = view.read(cx).window_key.clone();
    settings_dialog(&key, cx).update(cx, |dialog, cx| dialog.open_at("Studio MCP variables", cx));
}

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
            .child(
                div()
                    .flex_none()
                    .w(px(NAME))
                    .font_family("JetBrains Mono")
                    .child(text(field.name.clone())),
            )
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
            let mut replace = disclosure("api-approval-input-replace")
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
                for field in self.fields.iter().filter(|f| f.stored) {
                    replace = replace.child(self.row(field, cx));
                }
            }
            body = body.child(replace);
        }
        let minutes = [("minutes", kira_i18n::Arg::Count(self.keep_minutes))];
        let view = self.view.clone();
        let kept = action_button("api-approval-inputs-kept-for")
            .label(t(cx, studio::KEPT_INPUT_KEPT_FOR_LABEL, &minutes))
            .variant(ButtonVariant::Link)
            .on_press(move |_, cx| manage(&view, cx));
        mark("api-approval-inputs", body.child(div().flex().child(kept)))
    }
}

/// Where a request reads a variable.
fn site(field: &str, index: usize, cx: &App) -> String {
    let at = |message, name: String| t(cx, message, &[("name", name.into())]);
    match field {
        "url" => t(cx, studio::HTTP_URL_LABEL, &[]),
        "body" => t(cx, common::BODY_LABEL, &[]),
        "contentType" => t(cx, studio::KEPT_SITE_CONTENT_TYPE_LABEL, &[]),
        "header" => at(studio::KEPT_SITE_HEADER_LABEL, (index + 1).to_string()),
        "query" => at(studio::KEPT_SITE_QUERY_LABEL, (index + 1).to_string()),
        "form" => at(studio::KEPT_SITE_FORM_LABEL, (index + 1).to_string()),
        "statement" => t(cx, studio::DB_MCP_APPROVAL_DETAIL_STATEMENT_LABEL, &[]),
        _ => t(
            cx,
            common::FIELD_PARAMETER_NAMED_LABEL,
            &[("name", (index + 1).to_string().into())],
        ),
    }
}

fn millis(at: &str, cx: &App) -> i64 {
    let mut parsed = Clock::now(cx);
    if let Ok(found) = at.parse() {
        parsed = found;
    }
    parsed.as_millisecond()
}

/// What the name's tooltip says.
fn details(used: &KeptUse, cx: &App) -> Vec<String> {
    let translator = Translator::new(Clock::locale(cx).clone());
    let mut out = vec![if used.source.kind == "user" {
        t(cx, studio::KEPT_SUPPLIED_STATUS, &[])
    } else {
        let request = [("request", used.source.request.clone().into())];
        t(cx, studio::KEPT_SET_BY_LABEL, &request)
    }];
    out.push(used.source.client.clone());
    let now = Clock::now(cx).as_millisecond();
    let set = relative(&translator, millis(&used.created_at, cx), now);
    out.push(t(cx, studio::KEPT_LAST_SET_LABEL, &[("time", set.into())]));
    if let Some(time) = clock_time(millis(&used.expires_at, cx), &Clock::zone(cx)) {
        let time = [("time", time.into())];
        out.push(t(cx, studio::KEPT_EXPIRES_AT_STATUS, &time));
    }
    let mut sites: Vec<String> = used
        .sites
        .iter()
        .map(|s| site(&s.field, s.index, cx))
        .collect();
    sites.dedup();
    if !sites.is_empty() {
        let sites = [("sites", sites.join(", ").into())];
        out.push(t(cx, studio::KEPT_USED_IN_LABEL, &sites));
    }
    out.push(type_label(&used.r#type, used.items, cx));
    out.retain(|line| !line.is_empty());
    out
}

fn type_label(kind: &str, items: i64, cx: &App) -> String {
    let count = [("count", kira_i18n::Arg::Count(items))];
    match kind {
        "array" => t(cx, studio::KEPT_TYPE_ARRAY_STATUS, &count),
        "object" => t(cx, studio::KEPT_TYPE_OBJECT_STATUS, &count),
        "string" => t(cx, common::FIELD_TEXT_LABEL, &[]),
        "number" => t(cx, common::FIELD_NUMBER_LABEL, &[]),
        "boolean" => t(cx, studio::KEPT_TYPE_BOOLEAN_STATUS, &[]),
        _ => t(cx, studio::COMMON_NULL_VALUE_LABEL, &[]),
    }
}

fn time_left(expires_at: &str, cx: &App) -> String {
    let left = millis(expires_at, cx) - Clock::now(cx).as_millisecond();
    if left <= 0 {
        return t(cx, common::EXPIRED_STATUS, &[]);
    }
    let translator = Translator::new(Clock::locale(cx).clone());
    let time = compact_duration(&translator, left as f64, true);
    t(cx, common::LEFT_STATUS, &[("time", time.into())])
}

/// One temporary variable on one line: name, kind, value, time left, then `action`.
pub(super) fn variable(
    name: &str,
    secret: bool,
    preview: &str,
    details: Vec<String>,
    expires_at: Option<String>,
    action: Option<gpui::AnyElement>,
    cx: &App,
) -> gpui::Div {
    let kind = if secret {
        t(cx, common::SECRET_LABEL, &[])
    } else {
        t(cx, studio::KEPT_KIND_PLAIN_LABEL, &[])
    };
    let kind = badge(if secret {
        "kept-kind-secret"
    } else {
        "kept-kind-plain"
    })
    .variant(if secret {
        BadgeVariant::Warn
    } else {
        BadgeVariant::Info
    })
    .label(kind);
    let mut label = div()
        .id(gpui::SharedString::from(format!("kept-name-{name}")))
        .flex_none()
        .font_family("JetBrains Mono")
        .child(text(name.to_owned()));
    if let Some((first, rest)) = details.split_first() {
        let card = tooltip_card(first.clone())
            .details(rest.join("\n"))
            .testid("kept-details");
        label = label.tooltip(tooltip_of(card));
    }
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(lengths::S_3))
        .min_w_0()
        .h(px(lengths::CONTROL_H))
        .child(mark("kept-name", label))
        .child(kind)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family("JetBrains Mono")
                .child(text(preview.to_owned())),
        );
    if let Some(expires_at) = expires_at {
        let left = div()
            .flex_none()
            .text_color(colours::FG_MUTED.hsla())
            .child(text(time_left(&expires_at, cx)));
        row = row.child(mark("kept-expiry", left));
    }
    row.children(action)
}

/// The variables a request reads, listed above its text so they are seen before answering.
pub(super) struct KeptPanel {
    uses: Vec<KeptUse>,
    view: Entity<ApprovalsView>,
}

impl KeptPanel {
    pub(super) fn new(
        uses: Vec<KeptUse>,
        view: &Entity<ApprovalsView>,
        cx: &mut App,
    ) -> Entity<Self> {
        let view = view.clone();
        cx.new(|_| Self { uses, view })
    }
}

impl Render for KeptPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.clone();
        let manage_button = action_button("exec-approval-kept-manage")
            .label(t(cx, studio::KEPT_MANAGE_LABEL, &[]))
            .variant(ButtonVariant::Link)
            .on_press(move |_, cx| manage(&view, cx));
        let heading = div()
            .flex()
            .items_center()
            .justify_between()
            .child(text(t(cx, common::TEMPORARY_VARIABLES_LABEL, &[])))
            .child(manage_button);
        let rows = self.uses.iter().map(|used| {
            let clear = (!used.id.is_empty()).then(|| {
                let id = used.id.clone();
                action_button(format!("exec-approval-kept-{}-clear", used.name))
                    .icon("close")
                    .name(t(cx, common::ACTION_DELETE_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::KiraIcon)
                    .on_press(move |_, cx| {
                        let args = KeptClearArgs {
                            ids: vec![id.clone()],
                        };
                        let call = client::call(KEPT_VARS_SERVICE_CLEAR, (args,), cx);
                        log::fire(call, "approvals", "cannot clear a temporary variable", cx);
                    })
                    .into_any_element()
            });
            let row = variable(
                &used.name,
                used.secret,
                &used.preview,
                details(used, cx),
                Some(used.expires_at.clone()).filter(|at| !at.is_empty()),
                clear,
                cx,
            );
            mark(format!("exec-approval-kept-{}", used.name), row)
        });
        mark(
            "exec-approval-kept-panel",
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(heading)
                .children(rows),
        )
    }
}

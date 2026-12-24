//! Settings > Temporary variables: what the backend holds in memory, clearing it, and how long a
//! new value lasts. The agent never sees a value.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::AsyncAction;
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::number_stepper;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{
    KEPT_VARS_SERVICE_CLEAR_ALL, KEPT_VARS_SERVICE_LIST, KeptEntryView, KeptList,
    SETTINGS_SERVICE_SET, SettingsSetArgs,
};
use kira_wire::model::{DbMcpPatch, SettingsPatch};

use crate::approvals::KeptRow;

use super::{ask, muted, reset_button};

const RETENTION: (i64, i64) = (5, 240);
const RETENTION_TESTID: &str = "settings-kept-retention";

pub(crate) struct KeptPane {
    list: Option<Query<KeptList>>,
    rows: Vec<(KeptEntryView, Entity<KeptRow>)>,
    clear: AsyncAction,
    retention: AsyncAction,
    input: Entity<InputState>,
    /// The stored lifetime the input last showed.
    shown: Option<i64>,
    _subscriptions: Vec<Subscription>,
}

fn minutes(cx: &App) -> i64 {
    SettingsStore::get(cx).db_mcp.kept_retention_minutes
}

fn in_range(typed: &str) -> Option<i64> {
    let value: i64 = typed.trim().parse().ok()?;
    (RETENTION.0..=RETENTION.1)
        .contains(&value)
        .then_some(value)
}

impl KeptPane {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = Key::new(KEPT_VARS_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let input = cx.new(|cx| InputState::new(window, cx));
        let mut subscriptions: Vec<Subscription> =
            list.as_ref().map(|q| q.observe(cx)).into_iter().collect();
        subscriptions.push(SettingsStore::observe(cx));
        subscriptions.push(cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = input.read(cx).value();
                if let Some(value) = in_range(&typed).filter(|v| *v != minutes(cx)) {
                    this.save(value, cx);
                }
                cx.notify();
            }
        }));
        Self {
            list,
            rows: Vec::new(),
            clear: AsyncAction::default(),
            retention: AsyncAction::default(),
            input,
            shown: None,
            _subscriptions: subscriptions,
        }
    }

    fn save(&mut self, value: i64, cx: &mut Context<Self>) {
        self.shown = Some(value);
        let patch = SettingsPatch {
            db_mcp: Some(DbMcpPatch {
                kept_retention_minutes: Some(value),
                ..DbMcpPatch::default()
            }),
            ..SettingsPatch::default()
        };
        self.retention.run_latest(
            cx,
            |this: &mut Self| &mut this.retention,
            move |cx| client::call(SETTINGS_SERVICE_SET, (SettingsSetArgs { patch },), cx).wait(),
            |settings, _, cx| SettingsStore::apply(settings, cx),
        );
    }

    fn clear_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = cx.weak_entity();
        ask(
            t(cx, studio::SETTINGS_KEPT_CLEAR_ALL_TITLE, &[]),
            t(cx, studio::SETTINGS_KEPT_CLEAR_ALL_BODY, &[]),
            t(cx, common::ACTION_CLEAR_ALL_LABEL, &[]),
            window,
            cx,
            move |cx| {
                pane.update(cx, |this, cx| {
                    this.clear.run(
                        cx,
                        |this: &mut Self| &mut this.clear,
                        |cx| client::call(KEPT_VARS_SERVICE_CLEAR_ALL, [(); 0], cx).wait(),
                        |_, _, cx| {
                            client::invalidate(&Prefix::method(KEPT_VARS_SERVICE_LIST), cx);
                        },
                    );
                })
                .ok();
            },
        );
    }

    /// Keeps each row's entity, with what it revealed, while its variable is unchanged.
    fn sync_rows(&mut self, mut entries: Vec<KeptEntryView>, cx: &mut Context<Self>) {
        // RFC 3339 text in one zone sorts as time; newest first.
        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let mut held = std::mem::take(&mut self.rows);
        self.rows = entries
            .into_iter()
            .map(|entry| match held.iter().position(|(e, _)| *e == entry) {
                Some(at) => held.swap_remove(at),
                None => {
                    let row = cx.new(|_| KeptRow::listed(entry.clone()));
                    (entry, row)
                }
            })
            .collect();
    }

    fn body(&mut self, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let Some(list) = &self.list else {
            return (div().into_any_element(), false);
        };
        let state = list.state(cx);
        if let Some(data) = state.data.cloned() {
            self.sync_rows(data.entries, cx);
            if self.rows.is_empty() {
                let minutes = [("minutes", data.retention_minutes.into())];
                let empty = muted(t(cx, studio::SETTINGS_KEPT_EMPTY_EMPTY, &minutes));
                let empty = mark("settings-kept-empty", div().child(empty));
                return (empty.into_any_element(), false);
            }
            let rows = self
                .rows
                .iter()
                .map(|(_, row)| mark("settings-kept-entry", div().min_w_0().child(row.clone())));
            let list = mark(
                "settings-kept-list",
                div().flex().flex_col().min_w_0().children(rows),
            );
            return (list.into_any_element(), true);
        }
        if let Some(error) = state.error {
            let message = error_text(error);
            let retry = action_button("query-retry")
                .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::KiraLg)
                .on_press(|_, cx| {
                    client::invalidate(&Prefix::method(KEPT_VARS_SERVICE_LIST), cx);
                });
            let failed = mark("settings-kept-error", div().child(text(message)));
            let failed = alert(AlertVariant::Error).child(failed);
            let column = div().flex().flex_col().gap(px(lengths::S_1));
            return (column.child(failed).child(retry).into_any_element(), false);
        }
        let loading = muted(t(cx, common::STATE_LOADING_LOADING, &[]));
        (loading.into_any_element(), false)
    }

    fn retention_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let current = minutes(cx);
        if self.shown != Some(current) {
            self.shown = Some(current);
            self.input.update(cx, |input, cx| {
                input.set_value(current.to_string(), window, cx);
            });
        }
        let invalid = in_range(&self.input.read(cx).value()).is_none();
        let default = default_settings().db_mcp.kept_retention_minutes;
        let pane = cx.weak_entity();
        let reset = reset_button(
            "settings-reset-dbMcp-keptRetentionMinutes".into(),
            current == default,
            cx,
            move |_, cx| {
                pane.update(cx, |this, cx| {
                    this.save(default, cx);
                    this.shown = None;
                })
                .ok();
            },
        );
        let words = div()
            .flex_1()
            .min_w_0()
            .child(text(t(cx, studio::SETTINGS_KEPT_RETENTION_LABEL, &[])))
            .child(muted(t(
                cx,
                studio::SETTINGS_KEPT_RETENTION_DESCRIPTION,
                &[],
            )));
        let stepper = div()
            .w(px(96.0))
            .child(number_stepper(RETENTION_TESTID, &self.input).invalid(invalid));
        let row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .child(words)
            .child(stepper)
            .child(reset);
        let mut column = div().flex().flex_col().gap(px(lengths::S_1)).child(row);
        if invalid {
            let range = [("min", RETENTION.0.into()), ("max", RETENTION.1.into())];
            let words = t(cx, studio::SETTINGS_KEPT_RETENTION_ERROR, &range);
            column = column.child(mark(
                "settings-kept-retention-error",
                div().text_color(colours::ERROR.hsla()).child(text(words)),
            ));
        }
        if let Some(error) = self.retention.error() {
            column = column.child(mark(
                "settings-kept-retention-fail",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        column
    }
}

impl Render for KeptPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (body, any) = self.body(cx);
        let mut head = div().flex().justify_between().items_center().child(text(t(
            cx,
            common::TEMPORARY_VARIABLES_LABEL,
            &[],
        )));
        if any {
            let pane = cx.weak_entity();
            head = head.child(
                action_button("settings-kept-clear-all")
                    .label(t(cx, common::ACTION_CLEAR_ALL_LABEL, &[]))
                    .variant(ButtonVariant::LinkMeta)
                    .size(ButtonSize::Inline)
                    .pending(self.clear.pending())
                    .on_press(move |window, cx| {
                        pane.update(cx, |this, cx| this.clear_all(window, cx)).ok();
                    }),
            );
        }
        let intro = muted(t(cx, studio::SETTINGS_KEPT_INTRO_DESCRIPTION, &[]));
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_2))
            .min_w_0()
            .child(head)
            .child(intro)
            .child(body);
        if let Some(error) = self.clear.error() {
            column = column.child(mark(
                "settings-kept-clear-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        column.child(self.retention_field(window, cx))
    }
}

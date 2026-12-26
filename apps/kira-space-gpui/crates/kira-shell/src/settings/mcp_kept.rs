//! Settings > Temporary variables: what the backend holds in memory, clearing it, and how long a
//! new value lasts. The agent never sees a value.

use crate::field_error;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::dialogs::confirm::Question;
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::text::t;
use kira_core::view::confirm::ask_view;
use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_core::view::tree_panel;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::column;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, error_alert};
use kira_ui::controls::{CardVariant, card};
use kira_ui::controls::{InlineKind, field_help, hint, inline_state, muted_label};
use kira_ui::dialog_row;
use kira_ui::forms::{field_legend, number_stepper};
use kira_ui::grow;
use kira_ui::mark::{mark, text};
use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;
use kira_wire::bridge::{
    KEPT_VARS_SERVICE_CLEAR_ALL, KEPT_VARS_SERVICE_LIST, KeptEntryView, KeptList,
};
use kira_wire::model::{DbMcpPatch, SettingsPatch};

use crate::approvals::KeptRow;

use super::reset_button;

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
            move |cx| SettingsStore::send(patch, cx),
            |_, _, _| {},
        );
    }

    fn clear_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = Question::danger(
            t(cx, studio::SETTINGS_KEPT_CLEAR_ALL_TITLE, &[]),
            t(cx, studio::SETTINGS_KEPT_CLEAR_ALL_BODY, &[]),
            t(cx, common::ACTION_CLEAR_ALL_LABEL, &[]),
        );
        ask_view(question, window, cx, |this, _, cx| {
            this.clear.run(
                cx,
                |this: &mut Self| &mut this.clear,
                |cx| {
                    let call = client::call(KEPT_VARS_SERVICE_CLEAR_ALL, [(); 0], cx);
                    held(cx, call.wait(), |result, cx| {
                        if result.is_ok() {
                            client::invalidate(&Prefix::method(KEPT_VARS_SERVICE_LIST), cx);
                        }
                    })
                },
                |_, _, _| {},
            );
        });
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
                let words = t(cx, studio::SETTINGS_KEPT_EMPTY_EMPTY, &minutes);
                let empty = inline_state(InlineKind::Empty)
                    .marked("settings-kept-empty")
                    .child(text(words));
                return (empty.into_any_element(), false);
            }
            let density = tree_panel::density(cx);
            let rows = self.rows.iter().map(|(_, row)| {
                let line = dialog_row(Space::S0, density).child(grow().child(row.clone()));
                mark("settings-kept-entry", line)
            });
            let list = mark(
                "settings-kept-list",
                column(Space::S0).min_w_0().children(rows),
            );
            return (card(CardVariant::List).child(list).into_any_element(), true);
        }
        let retry = |_: &mut Window, cx: &mut App| {
            client::invalidate(&Prefix::method(KEPT_VARS_SERVICE_LIST), cx);
        };
        let read = match state.error {
            Some(error) => query_failed(error, retry),
            None => QueryState::Loading,
        };
        let read = query_state(QueryVariant::Inline, read, cx).error_testid("settings-kept-error");
        (read.element(), false)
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
        let words = grow()
            .child(muted_label(t(
                cx,
                studio::SETTINGS_KEPT_RETENTION_LABEL,
                &[],
            )))
            .child(field_help(t(
                cx,
                studio::SETTINGS_KEPT_RETENTION_DESCRIPTION,
                &[],
            )));
        let stepper = div().wide(Width::W24).child(
            number_stepper(RETENTION_TESTID, &self.input)
                .label(t(cx, studio::SETTINGS_KEPT_RETENTION_LABEL, &[]))
                .invalid(invalid),
        );
        let row = row(Space::S2)
            .items_start()
            .child(words)
            .child(stepper)
            .child(reset);
        let mut column = column(Space::S1).child(row);
        if invalid {
            let range = [("min", RETENTION.0.into()), ("max", RETENTION.1.into())];
            let words = t(cx, studio::SETTINGS_KEPT_RETENTION_ERROR, &range);
            column = column.child(field_error("settings-kept-retention-error", words));
        }
        column = column.children(error_alert(
            "settings-kept-retention-fail",
            self.retention.error().map(str::to_owned),
        ));
        column
    }
}

impl Render for KeptPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (body, any) = self.body(cx);
        let mut head = row(Space::S0).justify_between().child(field_legend(t(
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
        let intro = hint(t(cx, studio::SETTINGS_KEPT_INTRO_DESCRIPTION, &[]));
        let mut set = column(Space::S6).child(intro).child(body);
        set = set.children(error_alert(
            "settings-kept-clear-error",
            self.clear.error().map(str::to_owned),
        ));
        column(Space::S6)
            .child(head)
            .child(set.child(self.retention_field(window, cx)))
            .min_w_0()
    }
}

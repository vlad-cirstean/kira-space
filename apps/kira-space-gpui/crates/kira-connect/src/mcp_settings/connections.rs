//! Which connections the server exposes: a glance, and the way into the file that holds them.

use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::{CardVariant, InlineKind, card, hint, inline_state};
use kira_ui::forms::field_legend;
use std::collections::BTreeMap;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window,
};
use kira_core::text::t;
use kira_core::windows::Windows;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::Connections;
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::mark::{mark, text};
use kira_wire::bridge::MASK_RULES_SERVICE_COUNTS;
use kira_wire::model::ConnectionSummary;

use super::row;
use crate::dialogs::Dialogs;

pub(super) struct ConnectionsPane {
    connections: Entity<Connections>,
    masked: Option<Query<BTreeMap<String, i64>>>,
    _subscriptions: Vec<Subscription>,
}

/// The result review's state; empty while every mode follows the app setting.
fn review_status(conn: &ConnectionSummary, cx: &App) -> Option<String> {
    let review = &conn.mcp_review;
    let modes = [&review.read, &review.write, &review.ddl];
    let all = |mode: &str| modes.iter().all(|m| m.as_str() == mode);
    if all("inherit") {
        return None;
    }
    let message = if all("review") {
        studio::SETTINGS_DB_MCP_REVIEW_ALWAYS_STATUS
    } else if all("send") {
        studio::SETTINGS_DB_MCP_REVIEW_NEVER_STATUS
    } else {
        studio::SETTINGS_DB_MCP_REVIEW_MIXED_STATUS
    };
    Some(t(cx, message, &[]))
}

impl ConnectionsPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let connections = Connections::shared(cx);
        let masked = Key::new(MASK_RULES_SERVICE_COUNTS, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions: Vec<Subscription> =
            masked.as_ref().map(|q| q.observe(cx)).into_iter().collect();
        subscriptions.push(cx.observe(&connections, |_, _, cx| cx.notify()));
        Self {
            connections,
            masked,
            _subscriptions: subscriptions,
        }
    }

    fn record(&self, conn: &ConnectionSummary, masked: i64, cx: &App) -> AnyElement {
        let modes = [
            ("read", conn.mcp_read_mode.clone().into()),
            ("write", conn.mcp_write_mode.clone().into()),
            ("ddl", conn.mcp_ddl_mode.clone().into()),
        ];
        let message = if conn.mcp_auto_explain {
            studio::SETTINGS_DB_MCP_MODES_PLANS_STATUS
        } else {
            studio::SETTINGS_DB_MCP_MODES_STATUS
        };
        let mut words = column(Space::S1)
            .child(text(conn.name.clone()))
            .child(hint(t(cx, message, &modes)).min_w_0());
        if let Some(review) = review_status(conn, cx) {
            let testid = format!("db-mcp-connection-review-{}", conn.id);
            words = words.child(mark(testid, hint(review).min_w_0()));
        }
        let first = conn.mcp_description.split('\n').next().unwrap_or_default();
        if !first.is_empty() {
            words = words.child(hint(first.to_owned()).min_w_0());
        }
        let held = if conn.mcp_held {
            Some(studio::SETTINGS_DB_MCP_HELD_STATUS)
        } else if conn.mcp_queries_held {
            Some(studio::SETTINGS_DB_MCP_QUERIES_HELD_STATUS)
        } else {
            None
        };
        if let Some(held) = held {
            let testid = format!("db-mcp-connection-held-{}", conn.id);
            words = words.child(mark(testid, hint(t(cx, held, &[])).min_w_0()));
        }
        if masked > 0 {
            let count = [("count", kira_i18n::Arg::Count(masked))];
            let testid = format!("db-mcp-connection-masked-{}", conn.id);
            let status = t(cx, studio::SETTINGS_DB_MCP_MASKED_STATUS, &count);
            words = words.child(mark(testid, hint(status).min_w_0()));
        }
        let (variant, status) = if conn.mcp_enabled {
            (BadgeVariant::Ok, studio::SETTINGS_DB_MCP_EXPOSED_STATUS)
        } else {
            (BadgeVariant::Default, common::OFF_STATUS)
        };
        let state = badge(format!("db-mcp-connection-{}", conn.id))
            .variant(variant)
            .label(t(cx, status, &[]));
        let file = conn.file.clone();
        let edit = action_button(format!("db-mcp-connection-edit-{}", conn.id))
            .label(t(cx, common::ACTION_EDIT_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .disabled(file.is_empty())
            .on_press(move |window, cx| {
                let id = window.window_handle().window_id();
                if let Some(key) = Windows::key_of(id, cx) {
                    Dialogs::of(&key, cx).update(cx, |d, cx| d.open_file(&file, cx));
                }
            });
        let controls = kira_ui::row(Space::S3).child(state).child(edit);
        mark(
            format!("db-mcp-connection-row-{}", conn.id),
            row(words, controls, cx),
        )
        .into_any_element()
    }
}

impl Render for ConnectionsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let counts = self
            .masked
            .as_ref()
            .and_then(|q| q.state(cx).data.cloned())
            .unwrap_or_default();
        let records = self.connections.read(cx).records().to_vec();
        let body = column(Space::S6)
            .min_w_0()
            .child(hint(t(cx, studio::SETTINGS_DB_MCP_EXPOSED_DESCRIPTION, &[])).min_w_0())
            .child(hint(t(cx, studio::SETTINGS_DB_MCP_DEFAULTS_HINT, &[])).min_w_0());
        let body = if records.is_empty() {
            let words = t(cx, studio::SETTINGS_DB_MCP_EMPTY_EMPTY, &[]);
            let empty = inline_state(InlineKind::Empty)
                .marked("db-mcp-connections-empty")
                .child(text(words));
            body.child(empty)
        } else {
            let rows = records.iter().map(|conn| {
                let masked = counts.get(&conn.id).copied().unwrap_or_default();
                self.record(conn, masked, cx)
            });
            let list = mark("db-mcp-connections-list", column(Space::S0).children(rows));
            body.child(card(CardVariant::List).child(list))
        };
        let legend = field_legend(t(cx, studio::SETTINGS_DB_MCP_EXPOSED_LABEL, &[]));
        column(Space::S0).min_w_0().child(legend).child(body)
    }
}

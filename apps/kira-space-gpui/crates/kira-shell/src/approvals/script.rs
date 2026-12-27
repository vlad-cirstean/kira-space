//! How a `script.run` card reads: the command, with the folder on the target line and the
//! description, parameters and variables in details.

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use kira_core::approvals::{ApprovalKind, ApprovalsView, WherePart};
use kira_core::text::t;
use kira_core::view::approval::detail_row;
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::column;
use kira_ui::controls::data_text;
use kira_ui::controls::{KeyValueColumns, KeyValueDensity, key_value_list};
use kira_ui::mark::{mark, text};
use kira_ui::scale::Space;
use kira_wire::approvals::Item;
use serde::Deserialize;

use super::fold::folded;
use super::kinds::unreadable;

#[derive(Deserialize)]
struct Payload {
    description: String,
    command: String,
    params: Vec<Value>,
    env: Vec<Value>,
}

/// A secret's value never reaches this view; a saved one is named, not shown.
#[derive(Deserialize)]
struct Value {
    name: String,
    value: String,
    secret: bool,
    saved: bool,
}

fn parse(item: &Item) -> Option<Payload> {
    Payload::deserialize(&item.payload).ok()
}

pub(super) struct ScriptRun;

impl ApprovalKind for ScriptRun {
    fn operation(&self, _: &Item, cx: &App) -> SharedString {
        t(cx, common::RUN_UNTITLED_TITLE, &[]).into()
    }

    fn where_parts(&self, item: &Item, _cx: &App) -> Vec<WherePart> {
        vec![WherePart {
            text: item.target.location.clone().into(),
            label: Some("folder"),
            data: true,
            ..WherePart::default()
        }]
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        match parse(item) {
            Some(p) => cx.new(|_| Command(p.command)).into(),
            None => unreadable(item, view, cx),
        }
    }

    fn details(&self, item: &Item, _: &mut Window, cx: &mut App) -> Option<AnyView> {
        let p = parse(item)?;
        if p.description.is_empty() && p.params.is_empty() && p.env.is_empty() {
            return None;
        }
        Some(cx.new(|_| Details(p)).into())
    }
}

struct Command(String);

impl Render for Command {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let code = data_text(self.0.clone()).min_w_0();
        mark("db-mcp-approval-script-command", code)
    }
}

struct Details(Payload);

/// Name and value rows, the names as wide as the widest.
fn rows(testid: &'static str, row: &'static str, values: &[Value], cx: &App) -> gpui::Div {
    let marks: Vec<String> = values.iter().map(|v| format!("{row}-{}", v.name)).collect();
    let pairs = values.iter().map(|v| {
        let shown = if !v.secret {
            v.value.clone()
        } else if v.saved {
            t(cx, studio::DB_MCP_APPROVAL_SCRIPT_SECRET_SET_STATUS, &[])
        } else {
            t(
                cx,
                studio::DB_MCP_APPROVAL_SCRIPT_SECRET_MISSING_STATUS,
                &[],
            )
        };
        (v.name.clone(), shown)
    });
    let pairs: Vec<_> = pairs.collect();
    let list = folded(testid, pairs.len(), move |shown| {
        key_value_list(
            KeyValueDensity::Approval,
            KeyValueColumns::Auto,
            pairs.into_iter().take(shown),
        )
        .data_keys()
        .data_values()
        .row_marks(marks.into_iter().take(shown))
        .into_any_element()
    });
    div().child(mark(testid, div().child(list)))
}

impl Render for Details {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &self.0;
        let mut column = column(Space::S3);
        if !p.description.is_empty() {
            let description = div().child(text(p.description.clone()));
            column = column.child(detail_row(
                t(cx, common::FIELD_DESCRIPTION_LABEL, &[]),
                mark("db-mcp-approval-script-description", description),
            ));
        }
        if !p.params.is_empty() {
            column = column.child(detail_row(
                t(cx, studio::HTTP_PANE_PARAMS_LABEL, &[]),
                rows(
                    "db-mcp-approval-script-params",
                    "db-mcp-approval-script-param",
                    &p.params,
                    cx,
                ),
            ));
        }
        if !p.env.is_empty() {
            column = column.child(detail_row(
                t(cx, studio::DB_MCP_APPROVAL_DETAIL_ENV_LABEL, &[]),
                rows(
                    "db-mcp-approval-script-env",
                    "db-mcp-approval-script-env",
                    &p.env,
                    cx,
                ),
            ));
        }
        column
    }
}

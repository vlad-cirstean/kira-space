//! A held command result: exactly what the agent gets on Send, beside the call that made it.

use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use kira_core::approvals::{ApprovalKind, ApprovalsView, Verdict, WherePart};
use kira_core::text::t;
use kira_core::view::approval::boxed;
use kira_editor::{EditorLanguage, FittedCode};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::beautify;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::approvals::Item;
use kira_wire::bridge::{DB_MCP_SERVICE_PENDING_RESPONSE, DbMcpApprovalArgs, DbMcpPendingResponse};
use serde::Deserialize;

use super::exec::{self, View};
use super::exec_card::ExecCard;
use super::kinds::{
    KeptRow, Removed, Request, RequestView, request_box, result_verdict, staged_list, staged_rows,
    unreadable, where_data,
};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Payload {
    effect: String,
    tool: String,
    server: String,
    is_error: bool,
    view: Option<View>,
    response: Option<Sent>,
    #[serde(flatten)]
    filter: exec::Filter,
}

/// The request whose answer is held.
#[derive(Deserialize)]
struct Sent {
    host: String,
    #[serde(default)]
    masked: Option<Vec<String>>,
    method: String,
    url: String,
    request: Parts,
}

#[derive(Deserialize)]
struct Parts {
    #[serde(flatten)]
    rest: serde_json::Map<String, serde_json::Value>,
}

impl Sent {
    fn request(self) -> Option<Request> {
        let mut parts = self.request.rest;
        parts.insert("method".to_owned(), self.method.into());
        parts.insert("url".to_owned(), self.url.into());
        parts.entry("host").or_insert_with(|| self.host.into());
        serde_json::from_value(parts.into()).ok()
    }
}

fn parse(item: &Item) -> Option<Payload> {
    serde_json::from_value(item.payload.clone()).ok()
}

pub(super) struct ExecResponse;

impl ApprovalKind for ExecResponse {
    fn operation(&self, _: &Item, cx: &App) -> SharedString {
        t(cx, common::FIELD_RESULT_LABEL, &[]).into()
    }

    fn verdict(&self, item: &Item, cx: &App) -> Option<Verdict> {
        let read = parse(item)?.effect == "read";
        let ran = studio::DB_MCP_APPROVAL_VERDICT_DB_WRITE_RESULT_HINT;
        Some(result_verdict(read, ran, cx))
    }

    fn where_parts(&self, item: &Item, _cx: &App) -> Vec<WherePart> {
        let Some(p) = parse(item) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(response) = p.response {
            out.push(where_data(response.host, "host"));
        } else {
            for (value, label) in [(p.tool, "tool"), (p.server, "server")] {
                if !value.is_empty() {
                    out.push(where_data(value, label));
                }
            }
        }
        out.retain(|part| part.text.as_ref() != item.target.name);
        out
    }

    fn labels(&self, _: &Item, cx: &App) -> Option<(SharedString, SharedString)> {
        Some((
            t(cx, studio::DB_MCP_PREVIEW_SEND_LABEL, &[]).into(),
            t(cx, studio::DB_MCP_PREVIEW_WITHHOLD_LABEL, &[]).into(),
        ))
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let Some(p) = parse(item) else {
            return unreadable(item, view, cx);
        };
        let request_id = item
            .id
            .split_once(':')
            .map_or(item.id.as_str(), |(_, id)| id)
            .to_owned();
        let masked = p
            .response
            .as_ref()
            .and_then(|r| r.masked.clone())
            .unwrap_or_default();
        let request = p
            .response
            .and_then(Sent::request)
            .map(|request| RequestView::new(request, window, cx));
        let card = p.view.map(|view| {
            let raw = view.raw.clone();
            let mut card = ExecCard::new(false, p.effect.clone(), view, raw, Vec::new());
            card.prefix = "exec-review";
            cx.new(|_| card)
        });
        let (filter, failed) = (p.filter, p.is_error);
        cx.new(|cx| {
            let body = ResponseBody {
                request,
                card,
                masked,
                filter,
                failed,
                request_id,
                request_open: false,
                held: None,
                code: None,
                keep: Vec::new(),
                error: None,
                subscriptions: Vec::new(),
            };
            body.fetch(window, cx);
            body
        })
        .into()
    }

    fn sections(&self) -> bool {
        true
    }
}

struct ResponseBody {
    request: Option<RequestView>,
    card: Option<Entity<ExecCard>>,
    masked: Vec<String>,
    filter: exec::Filter,
    failed: bool,
    request_id: String,
    request_open: bool,
    held: Option<Rc<DbMcpPendingResponse>>,
    keep: Vec<Entity<KeptRow>>,
    subscriptions: Vec<Subscription>,
    /// The result as an editor, when it is JSON.
    code: Option<FittedCode>,
    error: Option<String>,
}

impl ResponseBody {
    fn fetch(&self, window: &mut Window, cx: &mut Context<Self>) {
        let args = DbMcpApprovalArgs {
            request_id: self.request_id.clone(),
        };
        let call = client::call(DB_MCP_SERVICE_PENDING_RESPONSE, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = call.wait().await;
            this.update_in(cx, |this, window, cx| {
                match answer {
                    Ok(held) => this.hold(held, window, cx),
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn hold(&mut self, held: DbMcpPendingResponse, window: &mut Window, cx: &mut Context<Self>) {
        let json = (!self.failed)
            .then(|| beautify::indent_json(&held.text))
            .flatten();
        self.code = json.map(|pretty| {
            FittedCode::new(
                "exec-review-result",
                EditorLanguage::Json,
                pretty,
                t(cx, common::FIELD_RESULT_LABEL, &[]),
                window,
                cx,
            )
        });
        self.keep = staged_rows(&held.keep, &self.request_id, "exec-review", cx);
        self.subscriptions.clear();
        for row in &self.keep {
            self.subscriptions.push(cx.subscribe_in(
                row,
                window,
                |this: &mut Self, _, _: &Removed, window, cx| this.fetch(window, cx),
            ));
        }
        self.held = Some(Rc::new(held));
    }

    fn result(&self, held: &DbMcpPendingResponse, cx: &App) -> gpui::Div {
        let mut column = div().flex().flex_col().gap(px(lengths::S_2));
        if let Some(code) = &self.code {
            column = column.child(code.element(cx));
        } else {
            let raw = div()
                .font_family("JetBrains Mono")
                .child(text(held.text.clone()));
            let raw = if self.failed {
                raw.text_color(colours::ERROR.hsla())
            } else {
                raw
            };
            column = column.child(mark("exec-review-result", raw));
        }
        if !self.masked.is_empty() {
            let names = [("names", self.masked.join(", ").into())];
            let words = t(cx, studio::DB_MCP_APPROVAL_API_MASKED_STATUS, &names);
            let words = div()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(words));
            column = column.child(mark("exec-review-mask", words));
        }
        column
    }
}

impl Render for ResponseBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div().flex().flex_col().gap(px(lengths::S_4));
        let Some(held) = self.held.clone() else {
            let words = self
                .error
                .clone()
                .unwrap_or_else(|| t(cx, common::STATE_LOADING_LOADING, &[]));
            let state = div().child(text(words));
            body = body.child(boxed("exec-review-box-state", state));
            return mark("exec-review-body", body);
        };
        body = body
            .child(boxed("exec-review-box-result", self.result(&held, cx)))
            .children(exec::filter("exec-review", &self.filter, cx));
        if !self.keep.is_empty() {
            let list = staged_list("exec-review-keep", &self.keep, cx);
            body = body.child(boxed("exec-review-box-keep", list));
        }
        let me = cx.weak_entity();
        let toggle = move |_: &mut Window, cx: &mut App| {
            me.update(cx, |this, cx| {
                this.request_open = !this.request_open;
                cx.notify();
            })
            .ok();
        };
        let content = self.request_open.then(|| {
            let request = self.request.as_ref().map(|r| r.element(cx));
            let call = div().children(request).children(self.card.clone());
            call.into_any_element()
        });
        body = body.child(request_box("exec-review-box-request", content, toggle, cx));
        mark("exec-review-body", body)
    }
}

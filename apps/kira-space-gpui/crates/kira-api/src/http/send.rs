//! Substitution of a request, and one send through the backend.

use gpui::{App, Context, Task};
use kira_core::clock::Clock;
use kira_core::ids::new_op_uuid;
use kira_core::text::t;
use kira_i18n::messages::catalog::{backend, studio};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::api::dynamic::{generate, is_catalogued};
use kira_studio::api::reference::ReferenceKind;
use kira_studio::api::request::HttpState;
use kira_studio::api::template::{Generate, Reference, Values, resolve};
use kira_studio::environments::{BINDING_ACTIVE, resolve_environment_id};
use kira_wire::bridge::{
    ENVIRONMENTS_SERVICE_EFFECTIVE, EnvironmentsEffectiveArgs, HTTP_SERVICE_SEND, HttpSendArgs,
};
use kira_wire::httpclient::{Body, Header, Response};

use super::view::HttpView;
use super::{Shared, is_private};

const CANCELLED_CODE: &str = "E_CANCELLED";

pub(super) struct Resolved {
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Body,
    pub refs: Vec<Reference>,
}

/// Fills plain values in every text the request sends; secrets stay literal. `dynamic` generates
/// values; without it a generator stays as written.
pub(super) fn resolve_request(
    state: &HttpState,
    values: &Values,
    mut dynamic: Option<Generate>,
) -> Resolved {
    let mut refs = Vec::new();
    let mut fill = |text: &str, url: bool| {
        // Each call borrows the generator anew.
        let generator: Option<Generate> = match dynamic.as_mut() {
            Some(g) => Some(&mut **g),
            None => None,
        };
        let (out, found) = resolve(text, values, generator, url);
        refs.extend(found);
        out
    };
    let url = fill(&state.url, true);
    let headers = state
        .wire_headers()
        .into_iter()
        .map(|h| Header {
            name: fill(&h.name, false),
            value: fill(&h.value, false),
        })
        .collect();
    let mut body = state.wire_body();
    body.raw = fill(&body.raw, false);
    body.code = fill(&body.code, false);
    for field in &mut body.url_encoded {
        field.name = fill(&field.name, false);
        field.value = fill(&field.value, false);
    }
    for field in &mut body.form_data {
        field.name = fill(&field.name, false);
        field.value = fill(&field.value, false);
        field.content_type = fill(&field.content_type, false);
    }
    Resolved {
        url,
        headers,
        body,
        refs,
    }
}

/// The references nothing fills, once per name.
pub(super) fn unresolved(refs: &[Reference]) -> Vec<&Reference> {
    let mut out: Vec<&Reference> = Vec::new();
    for r in refs {
        let missing = r.kind == ReferenceKind::Unknown
            || (r.kind == ReferenceKind::Dynamic && !is_catalogued(&r.name));
        if missing && !out.iter().any(|o| o.name == r.name) {
            out.push(r);
        }
    }
    out
}

pub(super) fn unresolved_hint(refs: &[&Reference], cx: &App) -> String {
    refs.iter()
        .map(|r| {
            if r.kind == ReferenceKind::Dynamic {
                t(
                    cx,
                    studio::API_COMMON_UNKNOWN_DYNAMIC_TOOLTIP,
                    &[("name", r.name.clone().into())],
                )
            } else {
                r.name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Default)]
pub(super) struct Run {
    pub running: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub response: Option<Response>,
    /// The op the backend was told of; `None` before the call leaves.
    op: Option<String>,
    task: Option<Task<()>>,
}

impl HttpView {
    /// The environment a send reads: a collection send passes the app's active one, since the
    /// backend applies the collection's binding.
    pub(super) fn send_environment(&self, collection_id: &str, cx: &App) -> String {
        let binding = if collection_id.is_empty() {
            self.state.environment.as_str()
        } else {
            BINDING_ACTIVE
        };
        resolve_environment_id(
            self.environments(cx),
            binding,
            self.environment_override.as_deref(),
        )
    }

    pub(super) fn send(&mut self, cx: &mut Context<Self>) {
        if self.run.running {
            return;
        }
        let collection_id = self.collection_id(cx);
        let environment_id = self.send_environment(&collection_id, cx);
        let rows = client::call(
            ENVIRONMENTS_SERVICE_EFFECTIVE,
            (EnvironmentsEffectiveArgs {
                environment_id: environment_id.clone(),
                collection_id: collection_id.clone(),
            },),
            cx,
        );
        self.run.running = true;
        self.run.cancelled = false;
        self.run.error = None;
        self.run.op = None;
        self.run.task = Some(cx.spawn(async move |this, cx| {
            let rows = rows.wait().await;
            let Ok(call) = this.update(cx, |view, cx| {
                view.start_send(rows, collection_id, environment_id, cx)
            }) else {
                return;
            };
            let Some(call) = call else {
                return;
            };
            let answer = call.wait().await;
            this.update(cx, |view, cx| view.settle_send(answer, cx))
                .ok();
        }));
        cx.notify();
    }

    fn start_send(
        &mut self,
        rows: Result<Vec<kira_wire::environments::EffectiveVariable>, CallError>,
        collection_id: String,
        environment_id: String,
        cx: &mut Context<Self>,
    ) -> Option<client::Call<Response>> {
        let rows = match rows {
            Ok(rows) => rows,
            Err(error) => {
                self.fail(error_text(&error), cx);
                return None;
            }
        };
        let mut scope = super::variables::Scope::default();
        scope.set(&rows);
        let now = Clock::now(cx).as_second();
        let mut dynamic = |name: &str| generate(name, now);
        let resolved = resolve_request(&self.state, &scope.values, Some(&mut dynamic));
        let missing = unresolved(&resolved.refs);
        if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|r| r.name.as_str()).collect();
            let message = t(
                cx,
                backend::STUDIO_HTTP_UNRESOLVED_VARIABLES_BODY,
                &[("names", names.join(", ").into())],
            );
            self.run.response = None;
            self.fail(message, cx);
            return None;
        }
        let op_id = new_op_uuid();
        self.run.op = Some(op_id.clone());
        cx.default_global::<Shared>()
            .running
            .insert(self.tab_id.clone(), op_id.clone());
        Some(client::call(
            HTTP_SERVICE_SEND,
            (HttpSendArgs {
                op_id,
                tab_id: self.tab_id.clone(),
                method: self.state.method.clone(),
                url: resolved.url,
                headers: resolved.headers,
                body: resolved.body,
                collection_id,
                environment_id,
                item_id: self.state.item_id.clone().unwrap_or_default(),
                incognito: is_private(&self.tab_id),
                options: self.state.wire_options(),
            },),
            cx,
        ))
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.run.running = false;
        self.run.error = Some(message);
        cx.notify();
    }

    fn settle_send(&mut self, answer: Result<Response, CallError>, cx: &mut Context<Self>) {
        cx.default_global::<Shared>().running.remove(&self.tab_id);
        self.run.running = false;
        self.run.op = None;
        match answer {
            Ok(response) => {
                self.run.response = Some(response);
                self.show_response(cx);
            }
            Err(CallError::Remote(e)) if e.code == CANCELLED_CODE => self.run.cancelled = true,
            Err(error) => {
                self.run.response = None;
                self.run.error = Some(error_text(&error));
            }
        }
        cx.notify();
    }

    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.run.running {
            return;
        }
        match &self.run.op {
            // The call reports the cancel.
            Some(op) => kira_studio::data::cancel(op, cx),
            None => {
                self.run.task = None;
                self.run.running = false;
                self.run.cancelled = true;
                cx.notify();
            }
        }
    }
}

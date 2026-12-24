//! One gRPC call: substitution, the send, and what its stream reports.

use std::collections::VecDeque;

use gpui::{Context, Task};
use kira_core::clock::Clock;
use kira_core::ids::new_op_uuid;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_studio::api::dynamic::generate;
use kira_studio::api::grpc::TlsMode;
use kira_studio::api::template::{Generate, Values, resolve};
use kira_wire::bridge::{
    ENVIRONMENTS_SERVICE_EFFECTIVE, EnvironmentsEffectiveArgs, GRPC_SERVICE_CALL, GrpcCallArgs,
    GrpcCallEvent,
};
use kira_wire::environments::EffectiveVariable;
use kira_wire::grpcclient::{CallResult, Message, MetaPair, Method, TlsConfig};

use super::view::GrpcView;
use crate::request::{RequestView as _, Shared, VarScope, is_private};

const CANCELLED_CODE: &str = "E_CANCELLED";

/// The newest messages a running stream keeps.
const HELD_MESSAGES: usize = 10_000;

#[derive(Default)]
pub(super) struct CallRun {
    pub running: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub result: Option<CallResult>,
    pub messages: VecDeque<Message>,
    /// Every message the call sent, dropped ones included.
    pub count: i64,
    pub bytes: i64,
    /// The call whose events apply; stays after it ends.
    id: String,
    /// The calls recorded in history so far.
    pub recorded: u64,
    noted: bool,
    /// Counts calls, so the list knows when its rows are another call's.
    pub started: u64,
    task: Option<Task<()>>,
}

impl CallRun {
    fn push(&mut self, messages: Vec<Message>) {
        for message in messages {
            self.count += 1;
            self.bytes += message.wire_bytes;
            self.messages.push_back(message);
        }
        while self.messages.len() > HELD_MESSAGES {
            self.messages.pop_front();
        }
    }

    fn note(&mut self) {
        if !self.noted {
            self.noted = true;
            self.recorded += 1;
        }
    }
}

/// Fills plain values; secrets stay literal. `dynamic` generates values.
pub(super) fn fill(
    text: &str,
    values: &Values,
    dynamic: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let generator: Option<Generate> = Some(dynamic);
    resolve(text, values, generator, false).0
}

pub(super) fn tls_of(mode: TlsMode, ca_file: &str, server_name: &str) -> TlsConfig {
    TlsConfig {
        enabled: mode == TlsMode::Tls,
        ca_file: ca_file.to_owned(),
        server_name: server_name.to_owned(),
    }
}

impl GrpcView {
    /// The method the schema knows under the chosen names.
    pub(super) fn chosen_method(&self) -> Option<&Method> {
        let (service, method) = (&self.state.service, &self.state.method);
        self.schema
            .held
            .as_ref()?
            .services
            .iter()
            .find(|s| s.full_name == *service)?
            .methods
            .iter()
            .find(|m| m.name == *method)
    }

    pub(super) fn call(&mut self, cx: &mut Context<Self>) {
        if self.run.running {
            return;
        }
        // A streaming method must not go out as unary while the schema is unread.
        let Some(streaming) = self.chosen_method().map(|m| m.server_streaming) else {
            self.run.error = Some(t(cx, studio::GRPC_CALL_METHOD_UNRESOLVED_ERROR, &[]));
            cx.notify();
            return;
        };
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
        let id = new_op_uuid();
        let recorded = self.run.recorded;
        let started = self.run.started + 1;
        self.run = CallRun {
            running: true,
            id: id.clone(),
            recorded,
            started,
            ..CallRun::default()
        };
        self.history.viewing = None;
        self.run.task = Some(cx.spawn(async move |this, cx| {
            let rows = rows.wait().await;
            let Ok(call) = this.update(cx, |view, cx| {
                view.start_call(rows, streaming, collection_id, environment_id, cx)
            }) else {
                return;
            };
            let Some(call) = call else {
                return;
            };
            let answer = call.wait().await;
            this.update(cx, |view, cx| view.settle_call(&id, streaming, answer, cx))
                .ok();
        }));
        cx.notify();
    }

    fn start_call(
        &mut self,
        rows: Result<Vec<EffectiveVariable>, CallError>,
        streaming: bool,
        collection_id: String,
        environment_id: String,
        cx: &mut Context<Self>,
    ) -> Option<client::Call<CallResult>> {
        let rows = match rows {
            Ok(rows) => rows,
            Err(error) => {
                self.run.running = false;
                self.run.error = Some(error_text(&error));
                cx.notify();
                return None;
            }
        };
        let mut scope = VarScope::default();
        scope.set(&rows);
        let now = Clock::now(cx).as_second();
        let mut dynamic = |name: &str| generate(name, now);
        let values = &scope.values;
        let target = fill(&self.state.target, values, &mut dynamic);
        let metadata = self
            .state
            .wire_metadata()
            .into_iter()
            .map(|p| MetaPair {
                name: fill(&p.name, values, &mut dynamic),
                value: fill(&p.value, values, &mut dynamic),
            })
            .collect();
        let message = fill(&self.state.message, values, &mut dynamic);
        cx.default_global::<Shared>()
            .running
            .insert(self.tab_id.clone(), self.run.id.clone());
        let state = &self.state;
        let args = GrpcCallArgs {
            op_id: self.run.id.clone(),
            tab_id: self.tab_id.clone(),
            window_key: self.win_key.clone(),
            streaming,
            descriptor_mode: state.descriptor_mode.name().to_owned(),
            target,
            tls: tls_of(state.tls_mode, &state.ca_file, &state.server_name),
            proto_path: state.proto_path.clone(),
            import_paths: state.import_paths.clone(),
            service: state.service.clone(),
            method: state.method.clone(),
            message_json: message,
            metadata,
            collection_id,
            environment_id,
            item_id: state.item_id.clone().unwrap_or_default(),
            incognito: is_private(&self.tab_id),
            timeout_ms: 0,
        };
        Some(client::call(GRPC_SERVICE_CALL, (args,), cx))
    }

    fn settle_call(
        &mut self,
        id: &str,
        streaming: bool,
        answer: Result<CallResult, CallError>,
        cx: &mut Context<Self>,
    ) {
        if self.run.id != id {
            return;
        }
        // The stream's last event already settled it.
        if !self.run.running {
            return;
        }
        cx.default_global::<Shared>().running.remove(&self.tab_id);
        self.run.running = false;
        match answer {
            Ok(mut result) => {
                if !streaming {
                    let messages = std::mem::take(&mut result.messages);
                    self.run.push(messages);
                }
                self.run.result = Some(result);
                self.run.note();
            }
            Err(CallError::Remote(e)) if e.code == CANCELLED_CODE => self.run.cancelled = true,
            Err(error) => self.run.error = Some(error_text(&error)),
        }
        cx.notify();
    }

    pub(super) fn apply_event(&mut self, event: GrpcCallEvent, cx: &mut Context<Self>) {
        if event.call_id != self.run.id {
            return;
        }
        self.run.push(event.messages);
        if event.done {
            cx.default_global::<Shared>().running.remove(&self.tab_id);
            self.run.running = false;
            match (event.error, event.status) {
                (Some(error), _) if error.code == CANCELLED_CODE => self.run.cancelled = true,
                (Some(error), _) => self.run.error = Some(error.message),
                (None, status) => self.run.result = status,
            }
            self.run.note();
        }
        cx.notify();
    }

    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        if !self.run.running {
            return;
        }
        // Before the call leaves there is no op to cancel.
        if cx
            .default_global::<Shared>()
            .running
            .contains_key(&self.tab_id)
        {
            kira_studio::data::cancel(&self.run.id, cx);
        } else {
            self.run.task = None;
            self.run.running = false;
            self.run.cancelled = true;
            cx.notify();
        }
    }
}

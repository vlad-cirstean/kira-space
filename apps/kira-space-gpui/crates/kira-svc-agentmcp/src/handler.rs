//! The MCP service of a request: a grant lists and calls its own tools only.

use std::sync::Arc;

use kira_agent_texts::registry::records::{CreateTaskVars, MaxVars, NoVars, ResultVar, StatusVars};
use kira_agent_texts::registry::{
    HEADLESS_FINISH_STEP_ACK, HEADLESS_SPACE_INSTRUCTIONS, HEADLESS_TOOL_CREATE_TASK,
    HEADLESS_TOOL_FINISH_STEP, HEADLESS_TOOL_STATE,
};
use kira_backend::guard_future;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, DiscoverResult,
    Implementation, InitializeRequestParams, InitializeResult, JsonObject, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::actions::{Run, artifact_blocks};
use crate::create_task::{self, CreateTaskArgs, CreateTaskResult, MAX_REPOS};
use crate::finish::{self, FinishArgs, STATUSES};
use crate::grants::{Caller, Core, Registration};
use crate::reply::{Item, Reply, Status};
use crate::schema;
use crate::space::{CREATE_TASK, FINISH_STEP, MAX_HANDOVER_BYTES, SERVER_NAME, STATE};
use crate::state::{self, ToolSet};
use crate::tools::{Progress, ToolCall, ToolContext, ToolError};

const GONE: &str = "The call ended: its run or session is gone.";

#[derive(Deserialize, JsonSchema)]
struct StateArgs {
    #[expect(
        dead_code,
        reason = "the schema's shape; the call is decoded by the action table"
    )]
    action: String,
    #[expect(
        dead_code,
        reason = "the schema's shape; the call is decoded by the action table"
    )]
    #[serde(default)]
    args: serde_json::Map<String, Value>,
}

fn refusal(text: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(text)])
}

/// A refusal is sent as written; anything else gets a generic text.
fn failure(tool: &str, error: ToolError) -> CallToolResult {
    match error {
        ToolError::Refused(text) => refusal(text),
        ToolError::Failed(error) => {
            tracing::warn!(scope = "ade", tool, err = %error, "agentmcp: space tool");
            refusal("Kira Space could not complete that. Try again, or ask the user.")
        }
    }
}

/// `arguments` as `T`; the refusal names the field, never its value.
fn arguments<T: serde::de::DeserializeOwned>(arguments: JsonObject) -> Result<T, CallToolResult> {
    serde_path_to_error::deserialize(Value::Object(arguments)).map_err(|error| {
        refusal(format!(
            "arguments do not match the tool's schema at {}.",
            error.path()
        ))
    })
}

/// `work`, or `None` once the grant is released or the client left.
async fn while_granted<T>(
    released: &CancellationToken,
    left: &CancellationToken,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        biased;
        () = released.cancelled() => None,
        () = left.cancelled() => None,
        done = work => Some(done),
    }
}

#[derive(Clone)]
pub(crate) struct Handler(pub(crate) Arc<Core>);

impl Handler {
    /// The grant behind a request, as the listener resolved it from the bearer token.
    fn caller(&self, context: &RequestContext<RoleServer>) -> Option<Registration> {
        let parts = context.extensions.get::<hyper::http::request::Parts>()?;
        // The service keeps this head: a request that still holds its token gets nothing.
        if parts.headers.contains_key(hyper::header::AUTHORIZATION) {
            return None;
        }
        let Caller(id) = *parts.extensions.get::<Caller>()?;
        self.0.grants.get(id)
    }

    fn instructions(&self, context: &RequestContext<RoleServer>) -> Option<String> {
        let space = self.caller(context)?.grant.space;
        space.then(|| HEADLESS_SPACE_INSTRUCTIONS.text(self.0.texts(), &NoVars::default()))
    }

    /// Built for each listing, so an edited text shows at the next one.
    fn tools(&self, set: ToolSet) -> Vec<Tool> {
        let texts = self.0.texts();
        let mut out = Vec::new();
        if set.finish {
            let results = vec![
                ResultVar {
                    id: finish::DONE.into(),
                    ok: true,
                    ..ResultVar::default()
                },
                ResultVar {
                    id: finish::FAILED.into(),
                    ..ResultVar::default()
                },
            ];
            let vars = serde_json::to_value(StatusVars { results }).unwrap_or_default();
            let id = HEADLESS_TOOL_FINISH_STEP.id();
            let mut input = schema::input::<FinishArgs>(texts, id, &[("status", vars)]);
            schema::set(&mut input, "status", "enum", json!(STATUSES));
            schema::non_empty(&mut input, &["status"]);
            let description = HEADLESS_TOOL_FINISH_STEP.text(texts, &NoVars::default());
            out.push(Tool::new(FINISH_STEP, description, Arc::new(input)));
        }
        if set.space {
            let mut description = HEADLESS_TOOL_STATE.text(texts, &NoVars::default());
            for action in set.actions() {
                description.push_str("\n- ");
                description.push_str(&action.line.text(texts, &NoVars::default()));
            }
            let input = schema::input::<StateArgs>(texts, HEADLESS_TOOL_STATE.id(), &[]);
            out.push(Tool::new(STATE, description, Arc::new(input)));
        }
        if set.spawn {
            let max = |max: usize| {
                let max = i64::try_from(max).unwrap_or(i64::MAX);
                serde_json::to_value(MaxVars { max }).unwrap_or_default()
            };
            let id = HEADLESS_TOOL_CREATE_TASK.id();
            let vars = [
                ("repos", max(MAX_REPOS)),
                ("brief", max(MAX_HANDOVER_BYTES)),
            ];
            let mut input = schema::input::<CreateTaskArgs>(texts, id, &vars);
            schema::set(&mut input, "repos", "type", json!(["null", "array"]));
            schema::non_empty(&mut input, &["title", "brief"]);
            let vars = CreateTaskVars {
                confirm: set.confirm,
            };
            let description = HEADLESS_TOOL_CREATE_TASK.text(texts, &vars);
            let mut tool = Tool::new(CREATE_TASK, description, Arc::new(input));
            tool.output_schema = Some(schema::output::<CreateTaskResult>());
            out.push(tool);
        }
        out
    }

    async fn finish_step(
        &self,
        caller: &Registration,
        cx: ToolContext,
        left: &CancellationToken,
        args: JsonObject,
    ) -> CallToolResult {
        let grant = &caller.grant;
        if grant.run_id.is_empty() {
            return refusal("finish_step: no run behind this call");
        }
        let finished = match arguments::<FinishArgs>(args)
            .and_then(|args| finish::check(args).map_err(refusal))
        {
            Ok(finished) => finished,
            Err(refused) => return refused,
        };
        self.0.finish(&grant.run_id, finished);
        let ack = HEADLESS_FINISH_STEP_ACK.text(self.0.texts(), &NoVars::default());
        let mut content = vec![ContentBlock::text(ack)];
        // The finish stands: a release, often its own effect, only drops the listing.
        let listing = artifact_blocks(&self.0, grant, cx);
        content.extend(
            while_granted(&caller.released, left, listing)
                .await
                .unwrap_or_default(),
        );
        CallToolResult::success(content)
    }

    async fn state(
        &self,
        caller: &Registration,
        set: ToolSet,
        cx: ToolContext,
        left: &CancellationToken,
        args: JsonObject,
    ) -> CallToolResult {
        let grant = &caller.grant;
        let (Some(space), false) = (self.0.space(), grant.task_id.is_empty()) else {
            return refusal("Kira tools are not available for this session.");
        };
        let call = match state::decode(args, set) {
            Ok(call) => call,
            Err(invalid) => {
                let mut item = Item::new("call", Status::Invalid, invalid.message);
                item.fix = invalid.fix;
                return Reply::new(vec![item], "Fix the call and call state again.")
                    .result(Vec::new());
            }
        };
        let run = Run {
            core: &self.0,
            grant,
            space,
            cx,
            call,
        };
        match while_granted(&caller.released, left, run.run()).await {
            Some(outcome) => outcome.reply.result(outcome.extra),
            None => refusal(GONE),
        }
    }

    async fn create_task(
        &self,
        caller: &Registration,
        cx: ToolContext,
        left: &CancellationToken,
        args: JsonObject,
    ) -> CallToolResult {
        let grant = &caller.grant;
        let orchestrator = self.0.orchestrator();
        let (Some(orchestrator), false) = (orchestrator, grant.task_id.is_empty()) else {
            return refusal("This tool is only available to a task's orchestrator.");
        };
        let args = match arguments::<CreateTaskArgs>(args)
            .and_then(|args| create_task::clean(args).map_err(refusal))
        {
            Ok(args) => args,
            Err(refused) => return refused,
        };
        let spawn = orchestrator.spawn_task(cx, args);
        let created = match while_granted(&caller.released, left, spawn).await {
            Some(Ok(created)) => created,
            Some(Err(error)) => return failure(CREATE_TASK, error),
            None => return refusal(GONE),
        };
        let value = serde_json::to_value(created).unwrap_or_default();
        let mut result =
            CallToolResult::success(vec![ContentBlock::text(kira_base::json::go_text(&value))]);
        result.structured_content = Some(value);
        result
    }
}

impl ServerHandler for Handler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, "1").with_title("Kira Space"))
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        context.peer.set_peer_info(request.clone());
        let mut info = self.negotiate_initialize(&request)?;
        info.instructions = self.instructions(&context);
        Ok(info)
    }

    async fn discover(
        &self,
        context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, ErrorData> {
        let versions = self.supported_protocol_versions().into_owned();
        let mut info = DiscoverResult::from_server_info(versions, self.get_info());
        info.instructions = self.instructions(&context);
        Ok(info)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let set = self
            .caller(&context)
            .map(|caller| caller.grant.tool_set())
            .unwrap_or_default();
        Ok(ListToolsResult::with_all_items(self.tools(set)))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let unavailable = || ErrorData::invalid_params("unknown tool", None);
        let caller = self.caller(&context).ok_or_else(unavailable)?;
        let grant = &caller.grant;
        let set = grant.tool_set();
        let tool = match request.name.as_ref() {
            FINISH_STEP if set.finish => FINISH_STEP,
            STATE if set.space => STATE,
            CREATE_TASK if set.spawn => CREATE_TASK,
            _ => return Err(unavailable()),
        };
        let args = request.arguments.unwrap_or_default();
        let verdict = self.0.on_call(|| ToolCall {
            tool: tool.to_owned(),
            run_id: grant.run_id.clone(),
            task_id: grant.task_id.clone(),
            session_id: grant.session_id.clone(),
            args: serde_json::to_vec(&args).unwrap_or_default(),
        });
        let cx = ToolContext {
            task_id: grant.task_id.clone(),
            run_id: grant.run_id.clone(),
            step_id: grant.step_id.clone(),
            session_id: grant.session_id.clone(),
            role: grant.role.clone(),
            progress: Progress::new(context.peer.clone(), context.meta.get_progress_token()),
        };
        let left = &context.ct;
        let work = async {
            match tool {
                FINISH_STEP => self.finish_step(&caller, cx, left, args).await,
                STATE => self.state(&caller, set, cx, left, args).await,
                _ => self.create_task(&caller, cx, left, args).await,
            }
        };
        let result = guard_future("agent server tool", work)
            .await
            .unwrap_or_else(|_| {
                tracing::error!(scope = "ade", tool, "agentmcp: tool panic");
                refusal("Kira Space could not complete that. Try again, or ask the user.")
            });
        if let Some(verdict) = verdict {
            let text: String = result
                .content
                .iter()
                .filter_map(|block| block.as_text())
                .map(|block| block.text.as_str())
                .collect();
            verdict(result.is_error == Some(true), &text);
        }
        Ok(result.into())
    }
}

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::{Request, StatusCode};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use kira_agent_texts::Defaults;
use kira_svc_agentmcp::artifacts::{Artifact, TaskArtifacts};
use kira_svc_agentmcp::create_task::{CreateTaskArgs, CreateTaskResult, TaskOutcome};
use kira_svc_agentmcp::finish::{Finish, OnFinish};
use kira_svc_agentmcp::space::{
    CancelOperationResult, CommentReplyResult, FinishStepArgs, LaunchAgentArgs, LaunchAgentResult,
    Message, MessageResult, PrepareResult, SERVER_NAME, StepEntry,
};
use kira_svc_agentmcp::tools::{OrchestratorTools, SpaceTools, ToolFuture};
use kira_svc_agentmcp::{
    Grant, GrantStore, Item, Options, Persisted, Server, Status, ToolContext, ToolError,
};
use kira_svc_agents::claude::Claude;
use kira_svc_agents::lookup::{LoginShell, Lookup, process_environ};
use kira_svc_agents::provider::Provider;
use serde_json::{Value, json};
use tempfile::TempDir;

pub(crate) fn claude() -> Arc<dyn Provider> {
    let lookup = Lookup::new(process_environ(), Arc::new(LoginShell));
    Arc::new(Claude::new(Arc::new(lookup), Vec::new()))
}

pub(crate) fn grant(set: impl FnOnce(&mut Grant)) -> Grant {
    let mut grant = Grant::new(claude());
    set(&mut grant);
    grant
}

/// A Space grant on task `t`.
pub(crate) fn space_grant(set: impl FnOnce(&mut Grant)) -> Grant {
    grant(|grant| {
        grant.task_id = "t".into();
        grant.space = true;
        set(grant);
    })
}

#[derive(Default)]
pub(crate) struct FakeSpace {
    calls: Mutex<Vec<String>>,
    pub(crate) steps: Mutex<Vec<Vec<StepEntry>>>,
}

impl FakeSpace {
    pub(crate) fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn done<T: Send + 'static>(&self, call: String, value: T) -> ToolFuture<'_, T> {
        self.calls.lock().unwrap().push(call);
        Box::pin(async move { Ok(value) })
    }
}

impl SpaceTools for FakeSpace {
    fn finish_step(&self, call: ToolContext, args: FinishStepArgs) -> ToolFuture<'_, String> {
        let line = format!(
            "finish|{}|{}|{:?}|{}",
            call.task_id, args.name, args.outcome, args.reason
        );
        self.done(line, "[x] 1 Plan".into())
    }

    fn set_steps(&self, call: ToolContext, steps: Vec<StepEntry>) -> ToolFuture<'_, String> {
        let line = format!("setsteps|{}|{}", call.task_id, steps.len());
        self.steps.lock().unwrap().push(steps);
        self.done(line, "[ ] 1 Plan".into())
    }

    fn enter_step(&self, call: ToolContext, name: String) -> ToolFuture<'_, String> {
        self.done(format!("enter|{}", call.task_id), format!("[>] 1 {name}"))
    }

    fn goto_step(&self, call: ToolContext, to: String, _reason: String) -> ToolFuture<'_, String> {
        self.done(format!("goto|{}", call.task_id), format!("[>] 1 {to}"))
    }

    fn decide_step(
        &self,
        call: ToolContext,
        name: String,
        _decision: String,
        _reason: String,
    ) -> ToolFuture<'_, String> {
        self.done(format!("decide|{}", call.task_id), format!("[x] 1 {name}"))
    }

    fn pick_workflow(
        &self,
        call: ToolContext,
        _workflow: String,
        _reason: String,
    ) -> ToolFuture<'_, ()> {
        self.done(format!("pick|{}", call.task_id), ())
    }

    fn set_status(&self, call: ToolContext, _text: String, _reason: String) -> ToolFuture<'_, ()> {
        self.done(format!("status|{}", call.task_id), ())
    }

    fn record_note(&self, call: ToolContext, _text: String) -> ToolFuture<'_, ()> {
        self.done(format!("note|{}", call.task_id), ())
    }

    fn send_message(&self, call: ToolContext, message: Message) -> ToolFuture<'_, MessageResult> {
        let result = MessageResult {
            delivered: vec![message.to],
            ..MessageResult::default()
        };
        self.done(format!("send|{}", call.task_id), result)
    }

    fn reply_comment(
        &self,
        _call: ToolContext,
        id: String,
        _text: String,
        resolve: bool,
    ) -> ToolFuture<'_, CommentReplyResult> {
        let result = CommentReplyResult {
            resolved: resolve,
            open: !resolve,
        };
        self.done(format!("reply|{id}"), result)
    }

    fn launch_agent(
        &self,
        call: ToolContext,
        args: LaunchAgentArgs,
    ) -> ToolFuture<'_, LaunchAgentResult> {
        let line = format!("spawn|{}|{}", call.task_id, args.name);
        let result = LaunchAgentResult {
            name: args.name,
            provider: "claude".into(),
            model: args.model,
            effort: args.effort,
            worktree: "/wt/1".into(),
            note: String::new(),
        };
        self.done(line, result)
    }

    fn read_agent(&self, call: ToolContext, name: String, limit: usize) -> ToolFuture<'_, String> {
        let line = format!("read|{}|{name}|{limit}", call.task_id);
        self.done(line, format!("{name}: idle."))
    }

    fn prepare_worktrees(&self, call: ToolContext, repo: String) -> ToolFuture<'_, PrepareResult> {
        let result = PrepareResult {
            items: vec![Item {
                id: "api".into(),
                status: Status::Done,
                message: "ready at /wt/1".into(),
                fix: String::new(),
            }],
            next: "Run code only where state.yaml repos[].prepare is ready.".into(),
        };
        self.done(format!("prepare|{}|{repo}", call.task_id), result)
    }

    fn list_artifacts(&self, call: ToolContext) -> ToolFuture<'_, TaskArtifacts> {
        let list = TaskArtifacts {
            artifacts: vec![Artifact {
                kind: "doc".into(),
                title: "d".into(),
                r#ref: "d.md".into(),
                source: "agent".into(),
                ..Artifact::default()
            }],
            gaps: Vec::new(),
        };
        self.done(format!("artifacts|{}", call.task_id), list)
    }

    /// `block` never ends, `progress` reports twice.
    fn cancel_operation(
        &self,
        call: ToolContext,
        op_id: String,
    ) -> ToolFuture<'_, CancelOperationResult> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("cancel|{}|{op_id}", call.task_id));
        Box::pin(async move {
            match op_id.as_str() {
                "progress" => {
                    call.progress.report("preparing one").await;
                    call.progress.report("preparing two").await;
                }
                "block" => std::future::pending().await,
                "broken" => return Err(ToolError::Failed("disk on fire".into())),
                _ => {}
            }
            Ok(CancelOperationResult {
                op_id,
                cancelled: true,
                ..CancelOperationResult::default()
            })
        })
    }
}

pub(crate) struct FakeOrchestrator;

impl OrchestratorTools for FakeOrchestrator {
    fn spawn_task(
        &self,
        _call: ToolContext,
        _args: CreateTaskArgs,
    ) -> ToolFuture<'_, CreateTaskResult> {
        Box::pin(async {
            Ok(CreateTaskResult {
                outcome: TaskOutcome::Created,
                task_id: String::new(),
                title: String::new(),
                next: String::new(),
            })
        })
    }
}

#[derive(Default)]
pub(crate) struct MemGrants {
    pub(crate) rows: Mutex<Vec<Persisted>>,
}

type StoreResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

impl GrantStore for MemGrants {
    fn put(&self, row: Persisted) -> StoreResult<()> {
        let mut rows = self.rows.lock().unwrap();
        rows.retain(|held| held.session != row.session || held.stored.hash != row.stored.hash);
        rows.push(row);
        Ok(())
    }

    fn delete(&self, session: &str, hash: &[u8]) -> StoreResult<()> {
        let mut rows = self.rows.lock().unwrap();
        rows.retain(|held| held.session != session || held.stored.hash != hash);
        Ok(())
    }

    fn list(&self, session: &str) -> StoreResult<Vec<Persisted>> {
        let mut rows = self.all()?;
        rows.retain(|held| held.session == session);
        Ok(rows)
    }

    fn all(&self) -> StoreResult<Vec<Persisted>> {
        Ok(self.rows.lock().unwrap().clone())
    }
}

/// A running server, its fake tools and the finishes it saw.
pub(crate) struct Rig {
    pub(crate) server: Server,
    pub(crate) space: Arc<FakeSpace>,
    pub(crate) finished: Arc<Mutex<Vec<String>>>,
    pub(crate) dir: TempDir,
}

pub(crate) fn options(dir: &Path) -> Options {
    Options {
        dir: dir.join("mcp"),
        texts: Arc::new(Defaults),
        space: None,
        orchestrator: None,
        on_finish: None,
        on_call: None,
        store: None,
        providers: Box::new(|id| (id == "claude").then(claude)),
    }
}

pub(crate) fn start(options: Options) -> Server {
    let (server, serving) = Server::new(options);
    tokio::spawn(serving);
    server
}

pub(crate) fn rig_with(set: impl FnOnce(&mut Options)) -> Rig {
    let dir = TempDir::new().unwrap();
    let space = Arc::new(FakeSpace::default());
    let finished = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&finished);
    let on_finish: OnFinish = Box::new(move |run: &str, finish: Finish| {
        seen.lock()
            .unwrap()
            .push(format!("{run}|{}", finish.status));
    });
    let mut options = options(dir.path());
    options.space = Some(space.clone());
    options.orchestrator = Some(Arc::new(FakeOrchestrator));
    options.on_finish = Some(on_finish);
    set(&mut options);
    Rig {
        server: start(options),
        space,
        finished,
        dir,
    }
}

pub(crate) fn rig() -> Rig {
    rig_with(|_| {})
}

/// What a CLI reads from its config file.
#[derive(Clone)]
pub(crate) struct Agent {
    pub(crate) url: String,
    pub(crate) authorization: String,
    http: Client<HttpConnector, Full<Bytes>>,
}

impl Agent {
    pub(crate) fn read(config: &Path) -> Self {
        let raw = std::fs::read(config).unwrap();
        let config: Value = serde_json::from_slice(&raw).unwrap();
        let entry = &config["mcpServers"][SERVER_NAME];
        let headers: HashMap<String, String> =
            serde_json::from_value(entry["headers"].clone()).unwrap();
        Self {
            url: entry["url"].as_str().unwrap().into(),
            authorization: headers["Authorization"].clone(),
            http: Client::builder(TokioExecutor::new()).build_http(),
        }
    }

    pub(crate) fn token(&self) -> &str {
        self.authorization.strip_prefix("Bearer ").unwrap()
    }

    /// The status and the body of one POST.
    pub(crate) async fn post(
        &self,
        headers: &[(&str, &str)],
        body: String,
    ) -> (StatusCode, String) {
        let mut request = Request::post(&self.url)
            .header("authorization", &self.authorization)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-06-18")
            .body(Full::new(Bytes::from(body)))
            .unwrap();
        for (name, value) in headers {
            request.headers_mut().insert(
                hyper::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
        }
        let response = self.http.request(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    /// Every message of the answer to one JSON-RPC request, the response last.
    pub(crate) async fn messages(&self, method: &str, params: Value) -> Vec<Value> {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let (status, body) = self.post(&[], request.to_string()).await;
        if body.starts_with('{') {
            return vec![serde_json::from_str(&body).unwrap()];
        }
        let messages: Vec<Value> = body
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .filter_map(|data| serde_json::from_str(data.trim()).ok())
            .collect();
        assert!(!messages.is_empty(), "{method}: {status} {body}");
        messages
    }

    pub(crate) async fn request(&self, method: &str, params: Value) -> Value {
        self.messages(method, params).await.pop().unwrap()
    }

    pub(crate) async fn initialize(&self) -> Value {
        let params = json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        });
        self.request("initialize", params).await
    }

    pub(crate) async fn tools(&self) -> Vec<Value> {
        let response = self.request("tools/list", json!({})).await;
        response["result"]["tools"].as_array().unwrap().clone()
    }

    pub(crate) async fn tool_names(&self) -> Vec<String> {
        self.tools()
            .await
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The `result` of a tool call, or `Null` when the call is a protocol error.
    pub(crate) async fn call(&self, tool: &str, args: Value) -> Value {
        let params = json!({"name": tool, "arguments": args});
        self.request("tools/call", params).await["result"].clone()
    }

    /// The first item of a `state` reply.
    pub(crate) async fn state(&self, action: &str, args: Value) -> Value {
        let result = self
            .call("state", json!({"action": action, "args": args}))
            .await;
        result["structuredContent"]["items"][0].clone()
    }
}

pub(crate) async fn until(what: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !what() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("condition");
}

pub(crate) fn files(dir: &TempDir) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir.path().join("mcp"))
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    found.sort();
    found
}

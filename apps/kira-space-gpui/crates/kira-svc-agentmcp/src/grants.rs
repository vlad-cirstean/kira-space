//! Who may call, with which token. Each grant gets its own bearer token in a file of mode 0600;
//! the token is in no argument list and no log.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kira_agent_texts::Source;
use kira_base::sync::lock;
use kira_base::token;
use kira_files::{Perm, Service, WriteOptions};
use kira_svc_agents::mcp::{MCP_CALL_TIMEOUT, McpServer};
use kira_svc_agents::provider::Provider;
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::finish::{Finish, OnFinish};
use crate::http;
use crate::space::{ROLE_ORCHESTRATOR, SERVER_NAME};
use crate::state::ToolSet;
use crate::tools::{OnCall, OrchestratorTools, SpaceTools, ToolCall, Verdict};

const CONFIG_SUFFIX: &str = ".mcp.json";

/// What one registration may do: a run grant reports through `finish_step`, a Space grant acts
/// on `task_id` alone.
#[derive(Clone)]
pub struct Grant {
    pub run_id: String,
    pub task_id: String,
    /// The Kira session record behind the call; empty outside the task board.
    pub session_id: String,
    pub space: bool,
    /// [`ROLE_ORCHESTRATOR`] for the task's session with no run, `step` for a run.
    pub role: String,
    /// Adds `create_task`: a top-level task's orchestrator.
    pub spawn: bool,
    /// Adds `agent.spawn` to a step agent; an orchestrator always has it.
    pub spawn_agents: bool,
    /// Words `create_task` as waiting for the user; fixed at launch.
    pub confirm_create: bool,
    /// The stage a task session without a run was opened for.
    pub step_id: String,
    /// The provider whose CLI the agent is; it writes the grant's MCP config.
    pub agent: Arc<dyn Provider>,
    /// Other servers written into the same config.
    pub extra: Vec<McpServer>,
    /// The loopback port of the runner's MCP proxy the agent reaches this server through; 0
    /// without one. Such a grant is stored, so its token outlives this process.
    pub runner_port: u16,
}

impl Grant {
    /// A grant that allows nothing yet.
    pub fn new(agent: Arc<dyn Provider>) -> Self {
        Self {
            run_id: String::new(),
            task_id: String::new(),
            session_id: String::new(),
            space: false,
            role: String::new(),
            spawn: false,
            spawn_agents: false,
            confirm_create: false,
            step_id: String::new(),
            agent,
            extra: Vec::new(),
            runner_port: 0,
        }
    }

    pub(crate) fn tool_set(&self) -> ToolSet {
        let orchestrator = self.space && self.role == ROLE_ORCHESTRATOR;
        ToolSet {
            finish: !self.run_id.is_empty() && !self.space,
            space: self.space,
            orchestrator,
            spawn: self.space && self.spawn,
            agents: orchestrator || (self.space && self.spawn_agents),
            confirm: self.space && self.spawn && self.confirm_create,
        }
    }

    /// The id a stored grant lives under: its Kira session, else its run.
    fn persist_key(&self) -> &str {
        if self.session_id.is_empty() {
            &self.run_id
        } else {
            &self.session_id
        }
    }

    /// The first part of its config file's name.
    fn file_stem(run_id: &str, task_id: &str) -> String {
        if run_id.is_empty() {
            format!("task-{task_id}")
        } else {
            run_id.to_owned()
        }
    }
}

/// A grant as stored, in the field names the Go app writes: everything but the provider (kept by
/// id) and the extra servers (they hold their own tokens).
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct GrantDoc {
    #[serde(rename = "RunID")]
    run_id: String,
    #[serde(rename = "TaskID")]
    task_id: String,
    #[serde(rename = "SessionID")]
    session_id: String,
    space: bool,
    role: String,
    spawn: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    spawn_agents: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    confirm_create: bool,
    #[serde(rename = "StepID")]
    step_id: String,
    agent: String,
    runner_port: u16,
}

/// A stored grant of an agent: the hash of its token, never the token.
#[derive(Clone)]
pub struct Persisted {
    pub session: String,
    pub stored: token::Stored,
    /// JSON text.
    pub grant: Vec<u8>,
}

pub type StoreError = Box<dyn Error + Send + Sync>;

/// Keeps the grants of runner agents across restarts. The rows are of kind `agent`.
pub trait GrantStore: Send + Sync {
    /// Adds the row, or replaces the one with the same session and hash.
    fn put(&self, row: Persisted) -> Result<(), StoreError>;
    fn delete(&self, session: &str, hash: &[u8]) -> Result<(), StoreError>;
    fn list(&self, session: &str) -> Result<Vec<Persisted>, StoreError>;
    /// The rows of every session.
    fn all(&self) -> Result<Vec<Persisted>, StoreError>;
}

/// Names ids and reasons, never a token or a file's content.
#[derive(Debug)]
pub struct GrantError(String);

impl GrantError {
    fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl fmt::Display for GrantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "agentmcp: {}", self.0)
    }
}

impl Error for GrantError {}

/// The grant a request's bearer token belongs to.
#[derive(Clone, Copy)]
pub(crate) struct Caller(pub(crate) u64);

#[derive(Clone)]
pub(crate) struct Registration {
    id: u64,
    pub(crate) grant: Arc<Grant>,
    token: token::Stored,
    /// Cancelled when the grant is released or the server closes.
    pub(crate) released: CancellationToken,
}

#[derive(Default)]
struct Table {
    seq: u64,
    live: Vec<Registration>,
    closed: bool,
}

#[derive(Default)]
pub(crate) struct Grants(Mutex<Table>);

impl Grants {
    fn add(&self, grant: Arc<Grant>, token: token::Stored) -> Result<u64, GrantError> {
        let mut table = lock(&self.0);
        if table.closed {
            return Err(GrantError::new("server is closed"));
        }
        table.seq += 1;
        let id = table.seq;
        table.live.push(Registration {
            id,
            grant,
            token,
            released: CancellationToken::new(),
        });
        Ok(id)
    }

    fn forget(&self, id: u64) {
        lock(&self.0).live.retain(|held| {
            if held.id == id {
                held.released.cancel();
            }
            held.id != id
        });
    }

    fn close(&self) {
        let mut table = lock(&self.0);
        table.closed = true;
        for held in table.live.drain(..) {
            held.released.cancel();
        }
    }

    pub(crate) fn get(&self, id: u64) -> Option<Registration> {
        lock(&self.0)
            .live
            .iter()
            .find(|held| held.id == id)
            .cloned()
    }

    /// Every entry is compared, each in constant time, with no early return.
    pub(crate) fn admit(&self, presented: &str) -> Option<Caller> {
        let mut found = None;
        for held in &lock(&self.0).live {
            if held.token.verify(presented) {
                found = Some(Caller(held.id));
            }
        }
        found
    }
}

/// What the requests are served with.
pub(crate) struct Core {
    pub(crate) grants: Grants,
    texts: Arc<dyn Source + Send + Sync>,
    space: Option<Arc<dyn SpaceTools>>,
    orchestrator: Option<Arc<dyn OrchestratorTools>>,
    on_finish: Option<OnFinish>,
    on_call: Option<OnCall>,
}

impl Core {
    pub(crate) fn texts(&self) -> &dyn Source {
        self.texts.as_ref()
    }

    pub(crate) fn space(&self) -> Option<&Arc<dyn SpaceTools>> {
        self.space.as_ref()
    }

    pub(crate) fn orchestrator(&self) -> Option<&Arc<dyn OrchestratorTools>> {
        self.orchestrator.as_ref()
    }

    pub(crate) fn finish(&self, run_id: &str, finish: Finish) {
        if let Some(on_finish) = &self.on_finish {
            on_finish(run_id, finish);
        }
    }

    pub(crate) fn on_call(&self, call: impl FnOnce() -> ToolCall) -> Option<Verdict> {
        self.on_call.as_ref().map(|on_call| on_call(call()))
    }
}

/// Resolves a stored grant's provider id.
pub type Providers = Box<dyn Fn(&str) -> Option<Arc<dyn Provider>> + Send + Sync>;

/// How a [`Server`] is set up. A Space grant needs `space`, a spawn grant `orchestrator`, a
/// runner grant `store`.
pub struct Options {
    /// The config files' folder, created with mode 0700.
    pub dir: PathBuf,
    pub texts: Arc<dyn Source + Send + Sync>,
    pub space: Option<Arc<dyn SpaceTools>>,
    pub orchestrator: Option<Arc<dyn OrchestratorTools>>,
    pub on_finish: Option<OnFinish>,
    pub on_call: Option<OnCall>,
    pub store: Option<Arc<dyn GrantStore>>,
    pub providers: Providers,
}

struct Listening {
    port: u16,
}

struct Inner {
    core: Arc<Core>,
    dir: PathBuf,
    store: Option<Arc<dyn GrantStore>>,
    providers: Providers,
    stop: CancellationToken,
    listening: Mutex<Option<Listening>>,
    /// Hands the listener to the driver, once.
    start: Mutex<Option<oneshot::Sender<TcpListener>>>,
}

/// The server of Kira's tools. It listens from the first grant on.
pub struct Server {
    inner: Arc<Inner>,
}

impl Server {
    /// The server and the future that serves it until [`Server::close`], which has to be driven
    /// on the runtime. Removes the config files a crash left.
    pub fn new(options: Options) -> (Self, impl Future<Output = ()> + Send + 'static) {
        let core = Arc::new(Core {
            grants: Grants::default(),
            texts: options.texts,
            space: options.space,
            orchestrator: options.orchestrator,
            on_finish: options.on_finish,
            on_call: options.on_call,
        });
        let stop = CancellationToken::new();
        let (start, started) = oneshot::channel();
        let serving = http::serve(started, Arc::clone(&core), stop.clone());
        let inner = Arc::new(Inner {
            core,
            dir: options.dir,
            store: options.store,
            providers: options.providers,
            stop,
            listening: Mutex::default(),
            start: Mutex::new(Some(start)),
        });
        inner.sweep();
        (Self { inner }, serving)
    }

    /// The loopback port, `None` before the first grant.
    pub fn port(&self) -> Option<u16> {
        lock(&self.inner.listening).as_ref().map(|at| at.port)
    }

    /// Mints a token and writes the grant's MCP config.
    pub fn register(&self, grant: Grant) -> Result<Registered, GrantError> {
        self.inner.register(grant)
    }

    /// Registers the stored grants of `session` again, with the hashes they were minted with, so
    /// the tokens its agents hold keep working. A session with no grant restores none.
    pub fn restore(&self, session: &str) -> Result<Restored, GrantError> {
        self.inner.restore(session)
    }

    /// Ends the waiting calls and stops serving. Stored grants stay.
    pub fn close(&self) {
        self.inner.core.grants.close();
        self.inner.stop.cancel();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.close();
    }
}

/// One live grant. No `Debug`: its file holds the token.
#[must_use = "release drops the grant and its config file"]
pub struct Registered {
    inner: Arc<Inner>,
    id: u64,
    path: PathBuf,
    session: String,
    /// Set for a stored grant.
    hash: Option<Vec<u8>>,
}

impl Registered {
    pub fn config_path(&self) -> &Path {
        &self.path
    }

    /// Removes the file, the registration and the stored row, and ends the calls that wait.
    /// Drops only this registration.
    pub fn release(self) {
        self.inner.remove_file(&self.path);
        self.inner.core.grants.forget(self.id);
        if let Some(hash) = &self.hash {
            self.inner.unpersist(&self.session, hash);
        }
    }
}

/// The grants of one session, restored.
pub struct Restored {
    inner: Arc<Inner>,
    session: String,
    held: Vec<(u64, Vec<u8>, Arc<Grant>)>,
}

impl Restored {
    pub fn grants(&self) -> impl Iterator<Item = &Grant> {
        self.held.iter().map(|(_, _, grant)| grant.as_ref())
    }

    /// Drops the restored grants and their rows.
    pub fn release(self) {
        for (id, hash, _) in &self.held {
            self.inner.core.grants.forget(*id);
            self.inner.unpersist(&self.session, hash);
        }
    }
}

/// Each extra server needs a name of its own, other than this server's.
fn check_extra(extra: &[McpServer]) -> Result<(), GrantError> {
    let mut seen = HashSet::from([SERVER_NAME]);
    for server in extra {
        if server.name.is_empty() || !seen.insert(&server.name) {
            return Err(GrantError::new(format!(
                "extra server name {:?} is empty or duplicate",
                server.name
            )));
        }
    }
    Ok(())
}

impl Inner {
    fn check(&self, grant: &Grant) -> Result<(), GrantError> {
        if grant.run_id.is_empty() && !grant.space {
            return Err(GrantError::new("grant allows nothing"));
        }
        if grant.space && (grant.task_id.is_empty() || self.core.space.is_none()) {
            return Err(GrantError::new("space grant needs a task and space tools"));
        }
        if grant.runner_port != 0 && (self.store.is_none() || grant.persist_key().is_empty()) {
            return Err(GrantError::new(
                "a runner grant needs a grant store and a session or run",
            ));
        }
        if grant.spawn && (!grant.space || self.core.orchestrator.is_none()) {
            return Err(GrantError::new(
                "spawn grant needs a space grant and orchestrator tools",
            ));
        }
        Ok(())
    }

    /// Binds the listener and hands it to the driver, once.
    fn listen(&self) -> Result<u16, GrantError> {
        let mut listening = lock(&self.listening);
        if let Some(at) = listening.as_ref() {
            return Ok(at.port);
        }
        if self.stop.is_cancelled() {
            return Err(GrantError::new("server is closed"));
        }
        let bind = || -> io::Result<(TcpListener, u16)> {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            listener.set_nonblocking(true)?;
            let port = listener.local_addr()?.port();
            Ok((listener, port))
        };
        let (listener, port) = bind().map_err(|error| GrantError::new(format!("bind: {error}")))?;
        let handed = lock(&self.start)
            .take()
            .is_some_and(|start| start.send(listener).is_ok());
        if !handed {
            return Err(GrantError::new("the server is not running"));
        }
        *listening = Some(Listening { port });
        Ok(port)
    }

    fn register(self: &Arc<Self>, grant: Grant) -> Result<Registered, GrantError> {
        self.check(&grant)?;
        check_extra(&grant.extra)?;
        let (secret, stored) =
            token::mint().map_err(|error| GrantError::new(format!("mint token: {error}")))?;
        Service::host_private()
            .mkdir_all(&self.dir)
            .map_err(|error| GrantError::new(format!("config dir: {error}")))?;
        let port = self.listen()?;
        let grant = Arc::new(grant);
        let id = self.core.grants.add(Arc::clone(&grant), stored.clone())?;
        let stem = Grant::file_stem(&grant.run_id, &grant.task_id);
        let registered = Registered {
            inner: Arc::clone(self),
            id,
            path: self.dir.join(format!("{stem}-{id}{CONFIG_SUFFIX}")),
            session: grant.persist_key().to_owned(),
            hash: (grant.runner_port != 0).then(|| stored.hash.clone()),
        };
        if grant.runner_port != 0
            && let Err(error) = self.persist(&grant, stored)
        {
            self.core.grants.forget(id);
            return Err(error);
        }
        let url_port = match grant.runner_port {
            0 => port,
            runner => runner,
        };
        let authorization = format!("Bearer {}", secret.reveal());
        let mut servers = vec![McpServer {
            name: SERVER_NAME.into(),
            url: format!("http://127.0.0.1:{url_port}{}", http::PATH),
            headers: [("Authorization".to_owned(), authorization)].into(),
            timeout: Some(MCP_CALL_TIMEOUT),
            ..McpServer::default()
        }];
        servers.extend(grant.extra.iter().cloned());
        let written = grant
            .agent
            .mcp_config(&servers)
            .map_err(|error| GrantError::new(format!("mcp config: {}", error.message)))
            .and_then(|config| {
                let options = WriteOptions {
                    mode: Some(0o600),
                    perm: Perm::Static,
                    ..WriteOptions::default()
                };
                Service::host_private()
                    .write(&registered.path, &config, &options)
                    .map(drop)
                    .map_err(|error| GrantError::new(format!("write mcp config: {error}")))
            });
        match written {
            Ok(()) => Ok(registered),
            Err(error) => {
                registered.release();
                Err(error)
            }
        }
    }

    fn persist(&self, grant: &Grant, stored: token::Stored) -> Result<(), GrantError> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let doc = GrantDoc {
            run_id: grant.run_id.clone(),
            task_id: grant.task_id.clone(),
            session_id: grant.session_id.clone(),
            space: grant.space,
            role: grant.role.clone(),
            spawn: grant.spawn,
            spawn_agents: grant.spawn_agents,
            confirm_create: grant.confirm_create,
            step_id: grant.step_id.clone(),
            agent: grant.agent.id().to_owned(),
            runner_port: grant.runner_port,
        };
        let failed = |error: StoreError| GrantError::new(format!("store grant: {error}"));
        let bytes = serde_json::to_vec(&doc).map_err(|error| failed(error.into()))?;
        store
            .put(Persisted {
                session: grant.persist_key().to_owned(),
                stored,
                grant: bytes,
            })
            .map_err(failed)
    }

    /// A row that stays is dropped by the next restore's release.
    fn unpersist(&self, session: &str, hash: &[u8]) {
        if let Some(store) = &self.store
            && let Err(error) = store.delete(session, hash)
        {
            tracing::warn!(scope = "ade", session, err = %error, "agentmcp: delete grant");
        }
    }

    fn decode(&self, raw: &[u8]) -> Result<Grant, GrantError> {
        // A `serde_json` error can quote its input: only its position is told.
        let doc: GrantDoc = serde_json::from_slice(raw).map_err(|error| {
            GrantError::new(format!(
                "stored grant: bad JSON at column {}",
                error.column()
            ))
        })?;
        let agent = (self.providers)(&doc.agent)
            .ok_or_else(|| GrantError::new(format!("provider {} is gone", doc.agent)))?;
        let grant = Grant {
            run_id: doc.run_id,
            task_id: doc.task_id,
            session_id: doc.session_id,
            space: doc.space,
            role: doc.role,
            spawn: doc.spawn,
            spawn_agents: doc.spawn_agents,
            confirm_create: doc.confirm_create,
            step_id: doc.step_id,
            runner_port: doc.runner_port,
            ..Grant::new(agent)
        };
        self.check(&grant)?;
        Ok(grant)
    }

    fn restore(self: &Arc<Self>, session: &str) -> Result<Restored, GrantError> {
        let mut restored = Restored {
            inner: Arc::clone(self),
            session: session.to_owned(),
            held: Vec::new(),
        };
        let Some(store) = &self.store else {
            return Ok(restored);
        };
        let rows = store
            .list(session)
            .map_err(|error| GrantError::new(format!("list grants of {session}: {error}")))?;
        self.listen()?;
        for row in rows {
            let hash = row.stored.hash.clone();
            let added = self.decode(&row.grant).and_then(|grant| {
                let grant = Arc::new(grant);
                let id = self.core.grants.add(Arc::clone(&grant), row.stored)?;
                Ok((id, grant))
            });
            match added {
                Ok((id, grant)) => restored.held.push((id, hash, grant)),
                Err(error) => {
                    // The rows stay: only what this call added is dropped.
                    for (id, _, _) in &restored.held {
                        self.core.grants.forget(*id);
                    }
                    return Err(GrantError::new(format!(
                        "restore grant of {session}: {}",
                        error.0
                    )));
                }
            }
        }
        Ok(restored)
    }

    fn remove_file(&self, path: &Path) {
        if let Err(error) = Service::host().remove(path)
            && path.exists()
        {
            tracing::warn!(scope = "ade", err = %error, "agentmcp: remove config");
        }
    }

    /// Removes the config files no stored grant can own.
    fn sweep(&self) {
        let rows = match &self.store {
            Some(store) => store.all(),
            None => Ok(Vec::new()),
        };
        // Without the rows no file is known to be left over.
        let Ok(rows) = rows else {
            return;
        };
        let stored: HashSet<String> = rows
            .iter()
            .filter_map(|row| serde_json::from_slice::<GrantDoc>(&row.grant).ok())
            .map(|doc| Grant::file_stem(&doc.run_id, &doc.task_id))
            .collect();
        let Ok(entries) = Service::host().read_dir(&self.dir) else {
            return;
        };
        for entry in entries {
            let Some(name) = entry.name.to_str() else {
                continue;
            };
            let Some(base) = name.strip_suffix(CONFIG_SUFFIX) else {
                continue;
            };
            let stem = base.rsplit_once('-').map_or(base, |(stem, _)| stem);
            if !stored.contains(stem) {
                self.remove_file(&self.dir.join(name));
            }
        }
    }
}

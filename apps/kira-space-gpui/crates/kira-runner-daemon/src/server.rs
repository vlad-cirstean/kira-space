//! One daemon of one state folder: its lock, its sockets, its services and its end.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_files::lock::{FileLock, try_lock};
use kira_files::{Service, WriteOptions};
use kira_process::socket::serve_unix;
use kira_runner_client::daemon::{
    HOOKS_SOCK_FILE, LOCK_FILE, SOCK_FILE, SOCK_PATH_FILE, STATE_FILE,
};
use serde::Serialize;
use tokio::net::UnixListener;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::config::{ChildEnv, Config};
use crate::desk::Desk;
use crate::hooks::Hooks;
use crate::manager::Manager;
use crate::mcp::{Ports, Proxy};
use crate::ops::Ops;
use crate::runtime::{Spawner, Starter};
use crate::{conn, paths};

const MIN_IDLE_TICK: Duration = Duration::from_millis(5);

/// The state folder's lock: one daemon per folder.
pub struct StateLock {
    _file: FileLock,
}

/// Makes the state folder and takes its lock. `None` when another daemon holds it.
pub fn lock_state(state: &Path) -> io::Result<Option<StateLock>> {
    std::fs::create_dir_all(state)?;
    paths::private(state)?;
    Ok(try_lock(&state.join(LOCK_FILE))?.map(|_file| StateLock { _file }))
}

/// `<state>/state.json`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateDoc<'a> {
    pid: u32,
    version: &'a str,
    sock: &'a str,
    hooks_sock: &'a str,
    started_ms: i64,
}

/// What every client link works with.
pub(crate) struct Shared {
    pub(crate) config: Arc<Config>,
    pub(crate) manager: Manager,
    pub(crate) ops: Arc<Ops>,
    pub(crate) hooks: Arc<Hooks>,
    pub(crate) desk: Desk,
    pub(crate) env: Arc<ChildEnv>,
    pub(crate) ports: Ports,
    pub(crate) hooks_sock: String,
    /// The links, listeners and services: stopped before the sessions close.
    pub(crate) serving: Spawner,
    /// Cancelled to ask the daemon to end.
    pub(crate) exit: CancellationToken,
    pub(crate) clients: AtomicUsize,
    last_busy: Mutex<i64>,
    idle_exit: AtomicBool,
}

impl Shared {
    fn now(&self) -> i64 {
        self.config.clock.now().timestamp().as_millisecond()
    }

    /// The idle time starts again.
    pub(crate) fn touch(&self) {
        let now = self.now();
        *lock(&self.last_busy) = now;
    }
}

/// What the daemon put on disk, removed before its lock is let go.
struct Published {
    state: PathBuf,
    sockets: Vec<PathBuf>,
    _lock: StateLock,
}

impl Drop for Published {
    fn drop(&mut self) {
        let named = [SOCK_PATH_FILE, STATE_FILE].map(|name| self.state.join(name));
        for path in self.sockets.iter().chain(&named) {
            if let Err(error) = paths::remove(path) {
                tracing::warn!(error = %error.kind(), "daemon file not removed");
            }
        }
        // The fallback socket folder, once both sockets are gone. It may hold another's file.
        for dir in self.sockets.iter().filter_map(|socket| socket.parent()) {
            if dir != self.state {
                std::fs::remove_dir(dir).ok();
            }
        }
    }
}

/// A serving daemon. [`Server::close`] ends it; dropping it kills nothing cleanly.
pub struct Server {
    shared: Arc<Shared>,
    /// The sessions' tasks: they outlive the links, and end after the sessions closed.
    sessions: Spawner,
    sock: PathBuf,
    published: Published,
}

/// Everything opened and bound, before anything is served.
struct Bound {
    links: UnixListener,
    hooks: UnixListener,
    sock: PathBuf,
    proxy: Proxy,
    ops: Arc<Ops>,
    sessions_manager: Manager,
}

impl Server {
    /// Opens the sessions an earlier daemon left, binds both sockets and starts serving. Needs a
    /// tokio runtime.
    pub async fn start(config: Config, state_lock: StateLock) -> io::Result<Self> {
        let config = Arc::new(config);
        let mut published = Published {
            state: config.state.clone(),
            sockets: Vec::new(),
            _lock: state_lock,
        };
        let handle = Handle::current();
        let serving = Spawner::new(handle.clone());
        let sessions = Spawner::new(handle.clone());
        let starter = Arc::new(Starter::new(handle)?);
        let env = Arc::new(ChildEnv::new(&config, serving.token().clone()));

        let bound = {
            let (config, sessions, env) = (Arc::clone(&config), sessions.clone(), Arc::clone(&env));
            let (links, link_path) = listen(&mut published, SOCK_FILE, "s")?;
            let (hooks, _) = listen(&mut published, HOOKS_SOCK_FILE, "h")?;
            serving
                .blocking(move || -> io::Result<Bound> {
                    let ops =
                        Ops::open(&config.state, Arc::clone(&config.clock), config.op_timeout)?;
                    let proxy = Proxy::bind(&config.state)?;
                    // Last: it ends the children an earlier daemon left, and nothing after it may
                    // fail without closing it.
                    let sessions_manager = Manager::open(config, sessions, starter, env)?;
                    Ok(Bound {
                        links,
                        hooks,
                        sock: link_path,
                        proxy,
                        ops: Arc::new(ops),
                        sessions_manager,
                    })
                })
                .await
                .map_err(io::Error::other)??
        };

        let manager = bound.sessions_manager.clone();
        let started = publish(&config, &published).and_then(|()| {
            let sink = Arc::new(manager.clone());
            Hooks::new(sink, config.decision_timeout, sessions.clone())
        });
        let hooks = match started {
            Ok(hooks) => Arc::new(hooks),
            Err(error) => {
                manager.close().await;
                return Err(error);
            }
        };

        let hooks_sock = published
            .sockets
            .last()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        let shared = Arc::new(Shared {
            manager,
            ops: bound.ops,
            hooks,
            desk: Desk::default(),
            env,
            ports: bound.proxy.ports(),
            hooks_sock,
            serving: serving.clone(),
            exit: CancellationToken::new(),
            clients: AtomicUsize::new(0),
            last_busy: Mutex::new(config.clock.now().timestamp().as_millisecond()),
            idle_exit: AtomicBool::new(false),
            config,
        });

        // The probe of the login shell runs now, so the first child does not wait for it.
        let probe = Arc::clone(&shared.env);
        serving.spawn(async move {
            probe.get().await;
        });
        serving.spawn(bound.proxy.serve(shared.desk.clone(), serving.clone()));
        serving.spawn(Arc::clone(&shared.ops).run(shared.desk.clone(), serving.clone()));
        serving.spawn(Arc::clone(&shared.hooks).serve(bound.hooks, serving.token().clone()));
        serving.spawn(accept(Arc::clone(&shared), bound.links));
        serving.spawn(watch_idle(Arc::clone(&shared)));

        tracing::info!(
            version = %shared.config.version,
            sock = %bound.sock.display(),
            "runner started"
        );
        Ok(Self {
            shared,
            sessions,
            sock: bound.sock,
            published,
        })
    }

    /// Cancelled once the daemon wants to end: it idled out, a client said so, or the caller.
    pub fn exit(&self) -> CancellationToken {
        self.shared.exit.clone()
    }

    pub fn idle_exited(&self) -> bool {
        self.shared.idle_exit.load(Ordering::Relaxed)
    }

    /// The unix socket clients dial.
    pub fn sock_path(&self) -> &Path {
        &self.sock
    }

    /// Stops serving, ends every session, then removes what was published and drops the lock.
    pub async fn close(self) {
        self.shared.serving.stop().await;
        self.shared.manager.close().await;
        self.sessions.stop().await;
        drop(self.published);
    }

    /// Serves until `stop` or until the daemon wants to end, then closes. True after an idle exit.
    pub async fn run(self, stop: &CancellationToken) -> bool {
        let exit = self.exit();
        tokio::select! {
            () = stop.cancelled() => {}
            () = exit.cancelled() => {}
        }
        let idle = self.idle_exited();
        self.close().await;
        idle
    }
}

fn listen(
    published: &mut Published,
    name: &str,
    short: &str,
) -> io::Result<(UnixListener, PathBuf)> {
    let (listener, path) = paths::listen(&published.state, name, short)?;
    published.sockets.push(path.clone());
    Ok((listener, path))
}

/// Writes `sockpath`, only when the socket had to move, and `state.json`.
fn publish(config: &Config, published: &Published) -> io::Result<()> {
    let files = Service::host_private();
    let write = |name: &str, bytes: &[u8]| {
        let path = config.state.join(name);
        files
            .write(&path, bytes, &WriteOptions::default())
            .map(drop)
            .map_err(io::Error::other)
    };
    let [sock, hooks] = [0, 1].map(|at| {
        published
            .sockets
            .get(at)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    if Path::new(&sock) != config.state.join(SOCK_FILE) {
        write(SOCK_PATH_FILE, sock.as_bytes())?;
    } else {
        paths::remove(&config.state.join(SOCK_PATH_FILE))?;
    }
    let doc = StateDoc {
        pid: std::process::id(),
        version: &config.version,
        sock: &sock,
        hooks_sock: &hooks,
        started_ms: config.clock.now().timestamp().as_millisecond(),
    };
    write(STATE_FILE, &serde_json::to_vec(&doc)?)
}

async fn accept(shared: Arc<Shared>, listener: UnixListener) {
    let stop = shared.serving.token().clone();
    serve_unix(listener, stop, |stream| {
        let shared = Arc::clone(&shared);
        async move {
            // Each link on a task of its own: its work must not hold back the others.
            let serving = shared.serving.clone();
            serving.spawn(conn::serve(shared, stream));
        }
    })
    .await;
}

/// Asks the daemon to end once it had no client and no live session for the idle time.
async fn watch_idle(shared: Arc<Shared>) {
    let limit = shared.config.idle_timeout;
    let tick = (limit / 10).max(MIN_IDLE_TICK);
    let limit = i64::try_from(limit.as_millis()).unwrap_or(i64::MAX);
    let stop = shared.serving.token().clone();
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(tick) => {}
        }
        if shared.clients.load(Ordering::Relaxed) > 0 || shared.manager.live() > 0 {
            shared.touch();
        }
        let idle = shared.now().saturating_sub(*lock(&shared.last_busy));
        if idle >= limit {
            shared.idle_exit.store(true, Ordering::Relaxed);
            tracing::info!("runner idle, exiting");
            shared.exit.cancel();
            return;
        }
    }
}

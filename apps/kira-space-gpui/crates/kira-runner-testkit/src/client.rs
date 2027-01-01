//! A client as the suite wants one, and what its tests wait on.

use std::collections::HashMap;
use std::io;
use std::iter::repeat;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::clock::deadline;
use kira_base::sync::lock;
use kira_runner_client::daemon::sock_path;
use kira_runner_client::{BoxError, Client, Config, Conn, Error, Options, SeqStore};
use kira_runner_proto::Driver;
use kira_runner_proto::message::{DebugInfo, MODE_PIPE, SpawnSpec};
use kira_runner_proto::transport::{Transport, UnixSocket};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::hooks::{Hooks, Token};

/// Names the suite's client and its runner version folder.
pub const NAME: &str = "chaos";
const GAP: Duration = Duration::from_millis(5);
const POLL: Duration = Duration::from_millis(2);
const ASK: Duration = Duration::from_secs(10);

/// A `SeqStore` in memory. It never moves a seq back, like the real table.
#[derive(Default)]
pub struct MemStore {
    seqs: Mutex<HashMap<String, u64>>,
}

impl MemStore {
    pub fn get(&self, id: &str) -> u64 {
        lock(&self.seqs).get(id).copied().unwrap_or_default()
    }
}

impl SeqStore for MemStore {
    fn last_seq<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<u64, BoxError>> {
        Box::pin(std::future::ready(Ok(self.get(id))))
    }

    fn set_last_seq<'a>(&'a self, id: &'a str, seq: u64) -> BoxFuture<'a, Result<(), BoxError>> {
        let mut seqs = lock(&self.seqs);
        let held = seqs.entry(id.to_owned()).or_default();
        *held = seq.max(*held);
        Box::pin(std::future::ready(Ok(())))
    }
}

pub fn options() -> Options {
    Options {
        kira_version: NAME.to_owned(),
        ..Options::default()
    }
}

/// A client that redials every 5 ms and turns offline after two failed dials. `adjust` may change
/// its config. The caller runs the driver.
pub fn client(
    transport: Arc<dyn Transport>,
    store: Arc<dyn SeqStore>,
    adjust: impl FnOnce(&mut Config),
) -> (Client, Driver) {
    let mut config = Config {
        transport,
        options: options(),
        store,
        backoff: Some(Arc::new(|| Box::new(repeat(GAP)))),
        offline_after: 2,
        on_state: None,
        intercept: None,
    };
    adjust(&mut config);
    Client::new(config)
}

/// The transport to the daemon of `state`, which must run already.
pub fn unix(state: &Path) -> UnixSocket {
    UnixSocket {
        path: sock_path(state),
    }
}

/// A client of the daemon in `state` with a store of its own.
pub fn plain(state: &Path) -> (Client, Driver) {
    client(Arc::new(unix(state)), Arc::new(MemStore::default()), |_| {})
}

/// A pipe session running `script` under sh.
pub fn pipe_spec(id: &str, script: &str) -> SpawnSpec {
    SpawnSpec {
        session: id.to_owned(),
        mode: MODE_PIPE.to_owned(),
        argv: vec!["sh".to_owned(), "-c".to_owned(), script.to_owned()],
        ..SpawnSpec::default()
    }
}

/// Polls `ok` until it holds; the error says what did not happen.
pub async fn wait_for(limit: Duration, what: &str, mut ok: impl FnMut() -> bool) -> io::Result<()> {
    let ends_at = deadline(limit);
    while !ok() {
        if deadline(Duration::ZERO) >= ends_at {
            let why = format!("timed out after {limit:?} waiting for {what}");
            return Err(io::Error::new(io::ErrorKind::TimedOut, why));
        }
        sleep(POLL).await;
    }
    Ok(())
}

/// Hooks reaching the daemon behind `conn`. A session's bearer is fetched per post; a daemon that
/// does not answer yields an empty one, so the post fails unacknowledged.
pub async fn hooks(conn: Conn) -> Result<Hooks, Error> {
    let socket = conn.hook_env("probe").await?.socket;
    Ok(Hooks::new(socket.into(), move |session| -> Token {
        let conn = conn.clone();
        Box::pin(async move {
            match timeout(ASK, conn.hook_env(&session)).await {
                Ok(Ok(env)) => env.token,
                _ => String::new(),
            }
        })
    }))
}

/// A daemon's own counts, over a link of their own. The daemon must run with `debug`.
pub async fn stats(transport: &dyn Transport) -> io::Result<DebugInfo> {
    let cancel = CancellationToken::new();
    let asked = async {
        let (conn, driver) = Conn::dial(&cancel, transport, options())
            .await
            .map_err(io::Error::other)?;
        let info = kira_runner_client::drive(driver, async move {
            let info = conn.debug().await;
            conn.close();
            info
        })
        .await;
        info.map_err(io::Error::other)
    };
    timeout(ASK, asked)
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

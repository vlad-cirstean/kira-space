//! A daemon in this process, and the runner host over it that keeps its rows in memory.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_runner_client::{BoxError, Client, Config, Options, SeqStore};
use kira_runner_daemon::config::Config as DaemonConfig;
use kira_runner_daemon::server::{Server, lock_state};
use kira_runner_proto::transport::UnixSocket;
use kira_svc_runner::rows::{LOCAL_HOST_ID, Row, Rows};
use kira_svc_runner::runs::{Remote, RunHost};

pub(crate) const LIMIT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(crate) struct Table {
    rows: Mutex<HashMap<String, Row>>,
    seqs: Mutex<HashMap<String, u64>>,
}

impl Table {
    pub(crate) fn seq(&self, session: &str) -> u64 {
        *self.seqs.lock().unwrap().get(session).unwrap_or(&0)
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.lock().unwrap().len()
    }
}

pub(crate) fn ready<'a, T: Send + 'a>(value: T) -> BoxFuture<'a, Result<T, BoxError>> {
    Box::pin(std::future::ready(Ok(value)))
}

impl SeqStore for Table {
    fn last_seq<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<u64, BoxError>> {
        ready(self.seq(session))
    }

    fn set_last_seq<'a>(
        &'a self,
        session: &'a str,
        seq: u64,
    ) -> BoxFuture<'a, Result<(), BoxError>> {
        self.seqs.lock().unwrap().insert(session.to_owned(), seq);
        ready(())
    }
}

impl Rows for Table {
    fn put(&self, row: Row) -> BoxFuture<'_, Result<(), BoxError>> {
        self.rows.lock().unwrap().insert(row.session.clone(), row);
        ready(())
    }

    fn get<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<Option<Row>, BoxError>> {
        ready(self.rows.lock().unwrap().get(session).cloned())
    }

    fn delete<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<(), BoxError>> {
        self.rows.lock().unwrap().remove(session);
        ready(())
    }
}

pub(crate) struct Fixture {
    pub(crate) client: Client,
    pub(crate) table: Arc<Table>,
    host: Option<Arc<dyn Remote>>,
}

impl RunHost for Fixture {
    fn id(&self) -> &str {
        LOCAL_HOST_ID
    }

    fn version(&self) -> &str {
        "test"
    }

    fn client(&self) -> Client {
        self.client.clone()
    }

    fn older<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<Client>, BoxError>> {
        ready(None)
    }

    fn rows(&self) -> &dyn Rows {
        self.table.as_ref()
    }

    fn remote(&self) -> Option<&dyn Remote> {
        self.host.as_deref()
    }
}

pub(crate) struct Runner {
    pub(crate) server: Server,
    pub(crate) fixture: Arc<Fixture>,
    pub(crate) table: Arc<Table>,
    pub(crate) dir: tempfile::TempDir,
}

pub(crate) async fn runner(host: Option<Arc<dyn Remote>>) -> Runner {
    serve(tempfile::tempdir().unwrap(), Arc::default(), host).await
}

/// A daemon on the state under `dir`, with a client of it.
pub(crate) async fn serve(
    dir: tempfile::TempDir,
    table: Arc<Table>,
    host: Option<Arc<dyn Remote>>,
) -> Runner {
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let lock = lock_state(&state).unwrap().unwrap();
    let mut config = DaemonConfig::new(state, "test".to_owned());
    config.probe_shell = false;
    let server = Server::start(config, lock).await.unwrap();
    let (client, driver) = Client::new(Config {
        transport: Arc::new(UnixSocket {
            path: server.sock_path().to_owned(),
        }),
        options: Options::default(),
        store: table.clone(),
        backoff: None,
        offline_after: 0,
        on_state: None,
        intercept: None,
    });
    tokio::spawn(driver);
    let fixture = Arc::new(Fixture {
        client,
        table: table.clone(),
        host,
    });
    Runner {
        server,
        fixture,
        table,
        dir,
    }
}

impl Runner {
    pub(crate) async fn close(self) {
        self.fixture.client.close().await;
        self.server.close().await;
    }
}

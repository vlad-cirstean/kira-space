//! A daemon of its own with hooks over a clean link: what a fault case runs on.

use std::sync::Arc;
use std::time::Duration;

use fastrand::Rng;
use kira_runner_client::Config;
use kira_runner_testkit::client::{MemStore, client, hooks, unix};
use kira_runner_testkit::hooks::Hooks;
use kira_runner_testkit::link::{Fault, FaultyTransport};
use kira_runner_testkit::program::PeerOptions;

use crate::common::{Running, run};
use crate::{daemon, link};

pub(crate) struct Bed {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) daemon: daemon::Daemon,
    pub(crate) link: link::Link,
    pub(crate) hooks: Hooks,
}

impl Bed {
    pub(crate) async fn new(options: PeerOptions) -> Self {
        let dir = tempfile::tempdir().expect("dir");
        let daemon = daemon::start(dir.path(), options).await;
        let link = link::open(dir.path()).await;
        let hooks = hooks((*link).clone()).await.unwrap();
        Self {
            dir,
            daemon,
            link,
            hooks,
        }
    }

    /// A client under test on `transport`.
    pub(crate) fn client(
        &self,
        transport: &FaultyTransport,
        adjust: impl FnOnce(&mut Config),
    ) -> Running {
        run(client(
            Arc::new(transport.clone()),
            Arc::new(MemStore::default()),
            adjust,
        ))
    }

    pub(crate) fn faulty(
        &self,
        rng: Rng,
        faulty: usize,
        jitter: Duration,
        kinds: &[Fault],
    ) -> FaultyTransport {
        FaultyTransport::random(unix(self.dir.path()), rng, faulty, jitter, kinds)
    }

    pub(crate) async fn close(self) {
        drop(self.hooks);
        self.link.close().await;
        self.daemon.close().await;
    }
}

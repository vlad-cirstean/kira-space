//! A `suitepeer` daemon for a case.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

use kira_runner_testkit::proc::{no_stray_groups, pgids};
use kira_runner_testkit::program::{Peer, PeerOptions};
use tokio::task::JoinHandle;

pub(crate) struct Daemon {
    peer: Peer,
    driver: JoinHandle<()>,
    state: PathBuf,
}

/// Starts a daemon on `state` and returns once it serves.
pub(crate) async fn start(state: &Path, options: PeerOptions) -> Daemon {
    let (peer, driver) = Peer::start(state, options).await.expect("suitepeer");
    Daemon {
        peer,
        driver: tokio::spawn(driver),
        state: state.to_owned(),
    }
}

impl Daemon {
    /// Closes the daemon; no agent group may outlive it.
    pub(crate) async fn close(self) {
        let groups = pgids(&self.state);
        self.peer.close().await.expect("close suitepeer");
        self.driver.await.expect("suitepeer driver");
        no_stray_groups(&groups).await.expect("stray groups");
    }
}

impl Deref for Daemon {
    type Target = Peer;

    fn deref(&self) -> &Peer {
        &self.peer
    }
}

impl DerefMut for Daemon {
    fn deref_mut(&mut self) -> &mut Peer {
        &mut self.peer
    }
}

//! A clean link of a case's own, beside the faulty one of the client under test.

use std::ops::Deref;
use std::path::Path;

use kira_runner_client::Conn;
use kira_runner_testkit::client::{options, unix};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub(crate) struct Link {
    conn: Conn,
    driver: JoinHandle<()>,
}

/// Dials the daemon of `state`, which must run.
pub(crate) async fn open(state: &Path) -> Link {
    let cancel = CancellationToken::new();
    let (conn, driver) = Conn::dial(&cancel, &unix(state), options())
        .await
        .expect("dial");
    Link {
        conn,
        driver: tokio::spawn(driver),
    }
}

impl Link {
    pub(crate) async fn close(self) {
        self.conn.close();
        self.driver.await.expect("link driver");
    }
}

impl Deref for Link {
    type Target = Conn;

    fn deref(&self) -> &Conn {
        &self.conn
    }
}

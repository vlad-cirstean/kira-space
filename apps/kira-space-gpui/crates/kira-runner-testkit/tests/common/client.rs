//! A client's driver, spawned for a case and joined at its end.

use std::ops::Deref;

use kira_runner_client::Client;
use kira_runner_proto::Driver;
use tokio::task::JoinHandle;

pub(crate) struct Running {
    client: Client,
    driver: JoinHandle<()>,
}

/// Spawns the driver of a client fresh from `client`.
pub(crate) fn run((client, driver): (Client, Driver)) -> Running {
    Running {
        client,
        driver: tokio::spawn(driver),
    }
}

impl Running {
    /// Closes the client and joins its driver, which fails the case when the driver panicked.
    pub(crate) async fn close(self) {
        self.client.close().await;
        self.driver.await.expect("client driver");
    }
}

impl Deref for Running {
    type Target = Client;

    fn deref(&self) -> &Client {
        &self.client
    }
}

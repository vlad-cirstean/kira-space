//! A bare link to a daemon for as long as one body runs, as a command on the host dials.

use kira_runner_client::{Conn, Options, drive};
use kira_runner_proto::transport::Transport;
use tokio_util::sync::CancellationToken;

pub(crate) async fn linked<T>(
    transport: &dyn Transport,
    name: &str,
    body: impl AsyncFnOnce(&Conn) -> T,
) -> T {
    let options = Options {
        kira_version: name.to_owned(),
        ..Options::default()
    };
    let (conn, driver) = Conn::dial(&CancellationToken::new(), transport, options)
        .await
        .expect("dial");
    drive(driver, async move {
        let out = body(&conn).await;
        conn.close();
        out
    })
    .await
}

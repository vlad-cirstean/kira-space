//! `StopAll`: ends every running session, answers, and with `exit` ends the daemon.

use std::time::Duration;

use kira_runner_proto::message::{DEFAULT_STOP_GRACE_MS, MAX_STOP_GRACE_MS, StopAll, StoppedAll};
use kira_runner_proto::write_frame;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::server::Shared;

/// How long the client has to close the stream once the daemon answered and is to exit.
const REPLY_WAIT: Duration = Duration::from_secs(5);

pub(crate) async fn all<S>(shared: &Shared, stream: &mut S, ask: &StopAll)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let grace = match ask.grace_ms {
        0 => DEFAULT_STOP_GRACE_MS,
        millis => millis.min(MAX_STOP_GRACE_MS),
    };
    let sessions = shared
        .manager
        .stop_all(Duration::from_millis(grace.into()))
        .await;
    tracing::info!(count = sessions.len(), exit = ask.exit, "runner stop all");
    let reply = StoppedAll {
        req: ask.req,
        sessions,
        ..StoppedAll::default()
    };
    let written = write_frame(stream, &reply.into()).await;
    if !ask.exit {
        return;
    }
    // A written reply is not a read one: closing now ends the client's whole link, which drops
    // what its stream still buffers. The client closes the stream once it has the reply.
    if written.is_ok() {
        let mut sink = tokio::io::sink();
        let drained = tokio::io::copy(stream, &mut sink);
        // A client that never closes is not waited for.
        drop(tokio::time::timeout(REPLY_WAIT, drained).await);
    }
    shared.exit.cancel();
}

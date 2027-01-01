//! SIGINT and SIGTERM as a cancellation, for the commands that have something to close.

use std::future::Future;
use std::io;

use tokio::signal::unix::{SignalKind, signal};
use tokio_util::sync::CancellationToken;

/// Runs `work` to its end and cancels its token on SIGINT or SIGTERM.
pub(crate) async fn interruptible<T, F>(work: impl FnOnce(CancellationToken) -> F) -> io::Result<T>
where
    F: Future<Output = T>,
{
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let cancel = CancellationToken::new();
    let work = work(cancel.clone());
    tokio::pin!(work);
    loop {
        tokio::select! {
            done = &mut work => return Ok(done),
            _ = interrupt.recv() => cancel.cancel(),
            _ = terminate.recv() => cancel.cancel(),
        }
    }
}

//! Copies two byte streams into each other and keeps each direction open until it ends. Git's
//! stateful protocol needs it: the client ends its request while the answer still flows.

use std::io;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::Notify;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use crate::transport::cancelled;

/// Copies `a` to `b` and `b` to `a`. An end of input on one side shuts down the other's write
/// side, so a tail crosses both ways. `b` is the side that finishes the exchange (the git
/// service): once it stops sending, `a` gets `grace` to finish, so a client that never hangs up
/// cannot pin the relay; zero means no limit. Returns when both directions ended, or with an
/// error when `cancel` fires. Neither side is closed here.
pub async fn relay<A, B>(
    a: &mut A,
    b: &mut B,
    grace: Duration,
    cancel: &CancellationToken,
) -> io::Result<()>
where
    A: AsyncRead + AsyncWrite + Unpin + ?Sized,
    B: AsyncRead + AsyncWrite + Unpin + ?Sized,
{
    // Not `copy_bidirectional`: an end that only says "already ended" in one direction must not
    // cut the other, and `a` is on a clock once `b` has ended.
    let (mut from_a, mut to_a) = tokio::io::split(a);
    let (mut from_b, mut to_b) = tokio::io::split(b);
    let answered = Notify::new();

    let forward = async {
        let limit = async {
            answered.notified().await;
            if grace.is_zero() {
                std::future::pending::<()>().await;
            }
            sleep(grace).await;
        };
        let copied = tokio::select! {
            copied = tokio::io::copy(&mut from_a, &mut to_b) => copied.map(drop),
            () = limit => Ok(()),
        };
        let shut = to_b.shutdown().await;
        harmless(copied).and(harmless(shut))
    };
    let back = async {
        let copied = tokio::io::copy(&mut from_b, &mut to_a).await.map(drop);
        let shut = to_a.shutdown().await;
        answered.notify_one();
        harmless(copied).and(harmless(shut))
    };

    tokio::select! {
        () = cancel.cancelled() => Err(cancelled()),
        (forward, back) = async { tokio::join!(forward, back) } => forward.and(back),
    }
}

/// Drops an error that only says a stream already ended.
fn harmless(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::NotConnected
            ) =>
        {
            Ok(())
        }
        other => other,
    }
}

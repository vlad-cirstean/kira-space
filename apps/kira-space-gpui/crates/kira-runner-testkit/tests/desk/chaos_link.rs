//! Faults on the runner link: lost, slowed, corrupted, duplicated and reordered.

use std::sync::Arc;
use std::time::Duration;

use fastrand::Rng;
use futures_util::future::BoxFuture;
use kira_runner_client::{
    BoxError, Config, Conn, DialError, Error, Handler, State, drive as run_driver,
};
use kira_runner_journal::Kind;
use kira_runner_proto::message::Record;
use kira_runner_proto::{HandshakeError, MAGIC};
use kira_runner_testkit::client::{options, pipe_spec, unix, wait_for};
use kira_runner_testkit::ledger::Ledger;
use kira_runner_testkit::link::{Fault, FaultyTransport, Plan};
use kira_runner_testkit::messages::Injector;
use kira_runner_testkit::scenario::{
    LIMIT, LINES, drive, finished, line_script, peer_options, subsequence_miss, want_lines,
};
use kira_runner_testkit::seeds;
use tokio_util::sync::CancellationToken;

use crate::bed::Bed;
use crate::harness::test;

/// One complete session over a link whose first dials carry random faults; how many fired.
async fn scenario(
    rng: Rng,
    faulty: usize,
    jitter: Duration,
    kinds: &[Fault],
    hooks: usize,
) -> usize {
    let bed = Bed::new(peer_options()).await;
    let transport = bed.faulty(rng, faulty, jitter, kinds);
    let c = bed.client(&transport, |_| {});
    let driven = drive(&c, &bed.hooks, bed.dir.path(), "s1", hooks)
        .await
        .unwrap();
    driven.verify(&bed.hooks, LINES).unwrap();
    c.close().await;
    bed.close().await;
    transport.fired()
}

/// Drop, half-close, truncation and partition: after each the client redials, reattaches from
/// its last seq, and the desktop still sees every record once and in order.
#[test]
fn chaos_link() {
    test(async || {
        let every = [
            Fault::Cut,
            Fault::Truncate,
            Fault::HalfClose,
            Fault::Partition,
        ];
        let runs: [(&str, usize, &[Fault]); 5] = [
            ("cut", 3, &[Fault::Cut]),
            ("truncate", 3, &[Fault::Truncate]),
            ("halfclose", 3, &[Fault::HalfClose]),
            ("partition", 2, &[Fault::Partition]),
            ("mixed", 5, &every),
        ];
        for (name, faulty, kinds) in runs {
            let mut fired = 0;
            seeds::each("chaos_link", usize::MAX, async |_, rng| {
                fired += scenario(rng, faulty, Duration::ZERO, kinds, 6).await;
            })
            .await
            .unwrap();
            let seeds = seeds::seeds(usize::MAX).unwrap().len();
            assert!(fired > 0 || seeds == 1, "{name} never fired in any seed");
        }
    });
}

/// Jitter on every read and write: slow, but nothing is lost or reordered.
#[test]
fn chaos_delay() {
    test(async || {
        seeds::each("chaos_delay", 8, async |_, rng| {
            let jitter = Duration::from_millis(6);
            scenario(rng, 0, jitter, &[], 6).await;
        })
        .await
        .unwrap();
    });
}

#[test]
fn chaos_delay_max() {
    test(async || {
        seeds::each("chaos_delay_max", 1, async |_, rng| {
            let jitter = Duration::from_millis(200);
            scenario(rng, 0, jitter, &[], 0).await;
        })
        .await
        .unwrap();
    });
}

/// How many bytes a dial writes and reads.
async fn handshake_bytes() -> (usize, usize) {
    let bed = Bed::new(peer_options()).await;
    let counted = FaultyTransport::new(unix(bed.dir.path()), 0, |_| Plan::default());
    let cancel = CancellationToken::new();
    let (conn, driver) = Conn::dial(&cancel, &counted, options()).await.unwrap();
    let (read, written) = run_driver(driver, async {
        let bytes = counted.bytes();
        conn.close();
        bytes
    })
    .await;
    bed.close().await;
    // The multiplexer's first frame, 8 bytes, follows the handshake.
    (written as usize - 8, read as usize)
}

/// One flipped byte in the handshake: the codec rejects it and the client redials, or the flip
/// lands in a value the runner accepts, or it reads as a refusal. Never a hang, and a client
/// that connects works.
#[test]
fn chaos_byte_flip() {
    test(async || {
        let (written, read) = handshake_bytes().await;
        seeds::each("chaos_byte_flip", usize::MAX, async |_, mut rng| {
            let bed = Bed::new(peer_options()).await;
            let on_write = rng.bool();
            // A flipped frame length makes a side wait for bytes that never come, until the
            // handshake times out: offset 0 read and the one behind the magic written.
            let after = if on_write {
                let at = rng.usize(0..written);
                if at == MAGIC.len() { at + 1 } else { at }
            } else {
                rng.usize(1..read)
            };
            let plan = Plan {
                fault: Fault::Flip,
                on_write,
                after,
                ..Plan::default()
            };
            let transport = FaultyTransport::new(unix(bed.dir.path()), rng.u64(..), move |n| {
                if n == 0 { plan } else { Plan::default() }
            });
            let c = bed.client(&transport, |_| {});
            wait_for(Duration::from_secs(30), "the client to settle", || {
                matches!(c.state().0, State::Connected | State::Failed)
            })
            .await
            .unwrap();
            if let (State::Failed, error) = c.state() {
                let Some(Error::Refused(error)) = error else {
                    panic!("failed with {error:?}, plan {plan:?}");
                };
                assert!(
                    matches!(
                        *error,
                        DialError::Handshake(
                            HandshakeError::Rejected { .. } | HandshakeError::BadMagic
                        )
                    ),
                    "{error}, plan {plan:?}"
                );
            } else {
                let driven = drive(&c, &bed.hooks, bed.dir.path(), "s1", 3)
                    .await
                    .unwrap();
                driven.verify(&bed.hooks, LINES).unwrap();
            }
            c.close().await;
            bed.close().await;
        })
        .await
        .unwrap();
    });
}

fn injecting(injector: Injector) -> impl FnOnce(&mut Config) {
    move |config| {
        config.intercept = Some(Arc::new(move |message| injector.intercept(message)));
    }
}

/// Records delivered twice: the client applies each seq once, so the view is complete, dense
/// and in order.
#[test]
fn chaos_duplicate() {
    test(async || {
        seeds::each("chaos_duplicate", usize::MAX, async |seed, _| {
            let bed = Bed::new(peer_options()).await;
            let transport = bed.faulty(seeds::rng(seed), 0, Duration::ZERO, &[]);
            let c = bed.client(&transport, injecting(Injector::new(seed, 0, 0.4)));
            let driven = drive(&c, &bed.hooks, bed.dir.path(), "s1", 6)
                .await
                .unwrap();
            driven.verify(&bed.hooks, LINES).unwrap();
            c.close().await;
            bed.close().await;
        })
        .await
        .unwrap();
    });
}

/// Records reordered inside a window of 4 and duplicated. The client has no reorder buffer, so
/// one that arrives below the applied seq is dropped: the view may skip records, but its seqs
/// only increase and every applied hook is one the daemon acknowledged.
#[test]
fn chaos_reorder() {
    test(async || {
        let mut skipped = 0;
        seeds::each("chaos_reorder", usize::MAX, async |seed, _| {
            let bed = Bed::new(peer_options()).await;
            let transport = bed.faulty(seeds::rng(seed), 0, Duration::ZERO, &[]);
            let c = bed.client(&transport, injecting(Injector::new(seed, 4, 0.2)));
            let driven = drive(&c, &bed.hooks, bed.dir.path(), "s1", 6)
                .await
                .unwrap();
            assert!(
                driven.session.error().is_none(),
                "{:?}",
                driven.session.error()
            );
            driven.ledger.check(false).unwrap();
            let acked: Vec<Vec<u8>> = bed
                .hooks
                .acked("s1")
                .into_iter()
                .map(String::into_bytes)
                .collect();
            let applied = driven.ledger.texts(Kind::Hook);
            assert_eq!(
                subsequence_miss(&applied, &acked),
                None,
                "an unacknowledged hook"
            );
            if driven.ledger.check(true).is_err() {
                skipped += 1;
            }
            c.close().await;
            bed.close().await;
        })
        .await
        .unwrap();
        let seeds = seeds::seeds(usize::MAX).unwrap().len();
        assert!(
            skipped > 0 || seeds == 1,
            "reordering never dropped a late record"
        );
    });
}

/// Applies to a ledger, then stays busy: a link that drops meanwhile must not cancel it between
/// the apply and the stored seq.
#[derive(Default)]
struct Busy(Ledger);

impl Handler for Busy {
    fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        Box::pin(async move {
            self.0.apply(record).await?;
            tokio::time::sleep(Duration::from_millis(5)).await;
            Ok(())
        })
    }
}

#[test]
fn chaos_drop_mid_apply() {
    test(async || {
        let bed = Bed::new(peer_options()).await;
        let transport = FaultyTransport::new(unix(bed.dir.path()), 0, |_| Plan::default());
        let c = bed.client(&transport, |_| {});
        c.start(pipe_spec("s1", &line_script(LINES))).await.unwrap();
        let busy = Arc::new(Busy::default());
        let session = c.open("s1", busy.clone()).await.unwrap();
        for at in [3, 12, 24] {
            wait_for(LIMIT, "records applied", || busy.0.count() >= at)
                .await
                .unwrap();
            transport.cut_last();
        }
        finished(&session, LIMIT).await.unwrap();
        busy.0.check(true).unwrap();
        assert_eq!(busy.0.texts(Kind::Line), want_lines(LINES));
        c.close().await;
        bed.close().await;
    });
}

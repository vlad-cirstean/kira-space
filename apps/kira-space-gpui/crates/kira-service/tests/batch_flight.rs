//! Batched output and shared calls.

#[cfg(test)]
mod cases {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use kira_service::testkit::{start, wait};
    use kira_service::{Batch, Flight, ServiceError};
    use tokio::sync::oneshot;

    #[test]
    fn batches_keep_order_under_a_slow_flush_and_nothing_follows_the_last() {
        let (_backend, ctx) = start(Vec::new()).unwrap();
        let (release, held) = mpsc::channel::<()>();
        let flushed = Arc::new(Mutex::new(Vec::<(Vec<u32>, Option<&'static str>)>::new()));
        let (log, mut first) = (flushed.clone(), true);
        let (batch, run) = Batch::new(
            Duration::from_millis(1),
            4,
            |_: &u32| 1,
            move |items, end| {
                if std::mem::take(&mut first) {
                    held.recv().ok();
                }
                log.lock().unwrap().push((items, end));
            },
        );
        let (done, finished) = mpsc::channel();
        ctx.spawn("batch", async move {
            run.await;
            done.send(()).ok();
            Ok(())
        });
        // The first flush waits; no push does.
        for item in 0..20 {
            batch.push(item);
        }
        batch.finish("end");
        batch.push(99);
        batch.finish("again");
        release.send(()).unwrap();
        finished.recv_timeout(Duration::from_secs(10)).unwrap();

        let flushed = flushed.lock().unwrap();
        let items: Vec<u32> = flushed
            .iter()
            .flat_map(|(items, _)| items.clone())
            .collect();
        assert_eq!(items, (0..20).collect::<Vec<_>>());
        let ends: Vec<_> = flushed.iter().filter_map(|(_, end)| *end).collect();
        assert_eq!(ends, ["end"]);
        assert_eq!(flushed.last().unwrap().1, Some("end"));
    }

    #[test]
    fn a_caller_that_leaves_does_not_end_the_shared_call() {
        let (_backend, ctx) = start(Vec::new()).unwrap();
        let inner = ctx.clone();
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = runs.clone();
        let got = wait(&ctx, async move {
            let flight = Flight::<&str, u32>::default();
            let (release, held) = oneshot::channel::<()>();
            let leaving = flight.run(&inner, "flight", "key", move |_| async move {
                counted.fetch_add(1, Ordering::SeqCst);
                held.await.ok();
                Ok(7)
            });
            // Polled once, then dropped.
            assert!(
                tokio::time::timeout(Duration::from_millis(20), leaving)
                    .await
                    .is_err()
            );
            let second = flight.run(&inner, "flight", "key", |_| async { Ok(0) });
            let (got, ()) = tokio::join!(second, async {
                release.send(()).ok();
            });
            let after = flight
                .run(&inner, "flight", "key", |_| async { Ok(1) })
                .await;
            (got.unwrap(), after.unwrap())
        })
        .unwrap();
        assert_eq!((got, runs.load(Ordering::SeqCst)), ((7, 1), 1));
    }

    #[test]
    fn a_panic_reaches_every_caller_and_frees_the_key() {
        let (_backend, ctx) = start(Vec::new()).unwrap();
        let inner = ctx.clone();
        let (one, two, after) = wait(&ctx, async move {
            let flight = Flight::<u8, u8>::default();
            let work = |_| async {
                tokio::task::yield_now().await;
                assert!(std::hint::black_box(false), "broken");
                Ok::<_, ServiceError>(0)
            };
            let (one, two) = tokio::join!(
                flight.run(&inner, "flight", 1, work),
                flight.run(&inner, "flight", 1, work),
            );
            let after = flight.run(&inner, "flight", 1, |_| async { Ok(5) }).await;
            (one.unwrap_err(), two.unwrap_err(), after.unwrap())
        })
        .unwrap();
        assert!(one.message.contains("broken"), "{}", one.message);
        assert_eq!(one.message, two.message);
        assert_eq!(after, 5);
    }
}

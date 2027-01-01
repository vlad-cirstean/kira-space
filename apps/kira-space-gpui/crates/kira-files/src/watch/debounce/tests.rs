use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{Notify, mpsc};
use tokio::time::{sleep, timeout};

use super::Debouncer;

#[tokio::test]
async fn a_steady_stream_still_runs_at_the_cap() {
    let (fired, mut runs) = mpsc::unbounded_channel();
    let (debouncer, future) = Debouncer::new(
        Duration::from_millis(80),
        Duration::from_millis(250),
        move || {
            let fired = fired.clone();
            async move { fired.send(()).unwrap() }
        },
    );
    let test = async {
        let steady = async {
            loop {
                debouncer.schedule();
                if timeout(Duration::from_millis(20), runs.recv())
                    .await
                    .is_ok()
                {
                    break;
                }
            }
        };
        timeout(Duration::from_secs(2), steady)
            .await
            .expect("never fired");
        debouncer.stop().await;
    };
    tokio::join!(future, test);
}

#[tokio::test]
async fn stop_waits_for_a_run_and_silences() {
    let calls = Arc::new(AtomicUsize::new(0));
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (count, begin, end) = (calls.clone(), started.clone(), release.clone());
    let (debouncer, future) = Debouncer::new(Duration::from_millis(1), Duration::ZERO, move || {
        let (count, begin, end) = (count.clone(), begin.clone(), end.clone());
        async move {
            if count.fetch_add(1, Ordering::SeqCst) == 0 {
                begin.notify_one();
                end.notified().await;
            }
        }
    });
    let test = async {
        debouncer.schedule();
        started.notified().await;
        let stop = debouncer.stop();
        tokio::pin!(stop);
        assert!(
            timeout(Duration::from_millis(50), &mut stop).await.is_err(),
            "stop returned while the run was under way"
        );
        release.notify_one();
        stop.await;
        debouncer.schedule();
        sleep(Duration::from_millis(50)).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    };
    tokio::join!(future, test);
}

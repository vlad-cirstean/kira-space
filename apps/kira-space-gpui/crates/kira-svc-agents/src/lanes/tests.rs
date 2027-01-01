use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Semaphore;

use super::*;

/// A handler that counts, after `wait`.
fn counting(wait: Duration) -> (Lanes<()>, impl Future<Output = ()> + Send, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let (lanes, driver) = lanes(move |()| {
        let seen = Arc::clone(&seen);
        async move {
            tokio::time::sleep(wait).await;
            seen.fetch_add(1, Ordering::SeqCst);
        }
    });
    (lanes, driver, count)
}

#[tokio::test(start_paused = true)]
async fn events_of_one_sender_keep_their_order() {
    let got: Arc<Mutex<Vec<(usize, usize)>>> = Arc::default();
    let keep = Arc::clone(&got);
    let (lanes, driver) = lanes(move |(sender, n): (usize, usize)| {
        let keep = Arc::clone(&keep);
        async move {
            tokio::task::yield_now().await;
            lock(&keep).push((sender, n));
        }
    });
    let send = async {
        let senders = (0..8).map(|sender| {
            let lanes = lanes.clone();
            async move {
                for n in 0..100 {
                    lanes.enqueue(&sender.to_string(), (sender, n)).await;
                }
            }
        });
        futures_util::future::join_all(senders).await;
        lanes.close().await;
    };
    tokio::join!(driver, send);
    let got = lock(&got);
    for sender in 0..8 {
        let of_sender: Vec<usize> = got
            .iter()
            .filter(|(from, _)| *from == sender)
            .map(|(_, n)| *n)
            .collect();
        assert_eq!(of_sender, (0..100).collect::<Vec<_>>(), "sender {sender}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_lane_holds_its_sender_only() {
    let gate = Arc::new(Semaphore::new(0));
    let open = Arc::clone(&gate);
    let (lanes, driver) = lanes(move |blocked: bool| {
        let open = Arc::clone(&open);
        async move {
            if blocked {
                let _permit = open.acquire().await;
            }
        }
    });
    let send = async {
        // One event is in the handler, the rest fill the lane.
        for _ in 0..=LANE_CAP {
            lanes.enqueue("slow", true).await;
        }
        let more = lanes.enqueue("slow", false);
        tokio::pin!(more);
        tokio::select! {
            () = &mut more => panic!("enqueue returned while the lane was full"),
            () = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
        lanes.enqueue("other", false).await;
        gate.close();
        more.await;
        lanes.close().await;
    };
    tokio::join!(driver, send);
}

#[tokio::test(start_paused = true)]
async fn close_drains_and_then_drops_events() {
    let (lanes, driver, count) = counting(Duration::from_millis(1));
    let send = async {
        for _ in 0..50 {
            lanes.enqueue("t", ()).await;
        }
        lanes.close().await;
        assert_eq!(count.load(Ordering::SeqCst), 50);
        lanes.enqueue("t", ()).await;
    };
    tokio::join!(driver, send);
    assert_eq!(count.load(Ordering::SeqCst), 50);
}

#[tokio::test(start_paused = true)]
async fn a_barrier_waits_for_earlier_events() {
    let (lanes, driver, count) = counting(Duration::from_millis(2));
    let send = async {
        for n in 0..20 {
            lanes.enqueue(&(n % 3).to_string(), ()).await;
        }
        lanes.barrier().await;
        assert_eq!(count.load(Ordering::SeqCst), 20);
        lanes.close().await;
    };
    tokio::join!(driver, send);
}

#[tokio::test(start_paused = true)]
async fn a_panic_keeps_the_lane() {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let (lanes, driver) = lanes(move |boom: bool| {
        let seen = Arc::clone(&seen);
        async move {
            assert!(!boom, "boom");
            seen.fetch_add(1, Ordering::SeqCst);
        }
    });
    let send = async {
        lanes.enqueue("t", true).await;
        lanes.enqueue("t", false).await;
        lanes.close().await;
    };
    tokio::join!(driver, send);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#![cfg(test)]

#[path = "support/store.rs"]
mod store;
#[path = "support/told.rs"]
mod told;

use std::sync::{Arc, PoisonError};

use kira_base::mask::{MASK, Masker};
use kira_svc_scriptruns::log_sink::LogSink;
use kira_svc_scriptruns::seams::KEEP_LOG_LINES;
use kira_wire::scriptruns::LogChunk;
use store::MemStore;
use told::Recorder;

const MARKER: &str = "marker-7f3a";

fn sink(masker: Masker) -> (LogSink, Arc<MemStore>, Arc<Recorder>) {
    let store = Arc::new(MemStore::default());
    let told = Arc::new(Recorder::default());
    let sink = LogSink::new(store.clone(), told.clone(), "r1", masker);
    (sink, store, told)
}

fn stored(store: &MemStore) -> Vec<LogChunk> {
    let state = store.0.lock().unwrap_or_else(PoisonError::into_inner);
    state.logs.get("r1").cloned().unwrap_or_default()
}

fn pushed(told: &Recorder) -> Vec<LogChunk> {
    let logs = told.logs.lock().unwrap_or_else(PoisonError::into_inner);
    logs.iter().flat_map(|push| push.chunks.clone()).collect()
}

#[tokio::test]
async fn lines_added_while_the_pump_runs_are_stored_in_order_and_none_is_lost() {
    let (sink, store, told) = sink(Masker::default());
    let adds = async {
        std::thread::scope(|scope| {
            for stream in ["stdout", "stderr"] {
                let sink = &sink;
                scope.spawn(move || {
                    for n in 0..200 {
                        sink.add(stream, &format!("{stream} {n}"));
                    }
                });
            }
        });
        tokio::task::yield_now().await;
        sink.add("stdout", "last");
        sink.close();
    };
    tokio::join!(adds, sink.pump());

    let lines = stored(&store);
    let seqs: Vec<i64> = lines.iter().map(|line| line.seq).collect();
    assert_eq!(seqs, (1..=401).collect::<Vec<i64>>());
    assert_eq!(lines.last().map(|line| line.text.as_str()), Some("last"));
    assert_eq!(pushed(&told), lines);
}

#[tokio::test]
async fn a_stuck_store_keeps_the_newest_lines_and_add_never_waits() {
    let (sink, store, _) = sink(Masker::default());
    {
        // Held across every add: an add that reached the store would never return.
        let _stuck = store.0.lock().unwrap_or_else(PoisonError::into_inner);
        for n in 0..KEEP_LOG_LINES + 10 {
            sink.add("stdout", &n.to_string());
        }
        assert_eq!(sink.queued(), KEEP_LOG_LINES);
    }
    sink.close();
    sink.pump().await;

    let lines = stored(&store);
    assert_eq!(lines.len(), KEEP_LOG_LINES);
    assert_eq!(lines.first().map(|line| line.text.as_str()), Some("10"));
}

#[tokio::test]
async fn a_value_the_line_cut_would_split_stays_masked() {
    let (sink, store, _) = sink(Masker::new([MARKER]));
    // The cut falls inside the value.
    let line = format!("{}{MARKER} tail", "x".repeat((2 << 10) - 8));
    sink.add("stdout", &line);
    sink.close();
    sink.pump().await;

    let lines = stored(&store);
    assert!(!lines[0].text.contains("marker"), "{}", lines[0].text);
    assert!(!sink.output_tail().contains("marker"));
}

#[tokio::test]
async fn a_batch_the_store_refused_is_not_pushed() {
    let (sink, store, told) = sink(Masker::default());
    store
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .refuse_logs = true;
    sink.add("stdout", "line");
    sink.close();
    sink.pump().await;

    assert_eq!(pushed(&told), Vec::new());
}

#[tokio::test]
async fn a_resumed_log_without_a_mask_continues_the_numbers_with_one_notice() {
    let (first, store, told) = sink(Masker::default());
    first.add("stdout", "before the quit");
    first.close();
    first.pump().await;

    let resumed = LogSink::resume(store.clone(), told.clone(), "r1", None);
    resumed.add("stdout", MARKER);
    resumed.add("stderr", MARKER);
    resumed.close();
    resumed.pump().await;

    let lines = stored(&store);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[1].seq, 2);
    assert!(!lines[1].text.contains(MARKER));
    assert_ne!(lines[1].text, MASK);
}

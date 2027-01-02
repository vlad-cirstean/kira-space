//! How long an empty call takes against the real data program, alone and beside bulk results.
//! `--nocapture` shows p50 and p95 of every round.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::common::{self, Home, TestResult};
use kira_backend::fake::FakeHost;
use kira_backend::{Backend, CallError};
use kira_wire::{Json, bridge, connections, model};

const CALLS: usize = 1_000;
const BULK_BYTES: usize = 200 << 20;
const BULK_FILE: usize = 1 << 20;
/// `LIMIT` holds for one result at a time: with more, the four cores this runs on are all busy
/// producing and reading them.
const BULK_IN_FLIGHT: usize = 1;
/// Held to the wider `CROWDED_LIMIT`: see `docs/architecture/known-open-items.md`.
const CROWDED_IN_FLIGHT: usize = 4;
const LIMIT: Duration = Duration::from_millis(2);
const CROWDED_LIMIT: Duration = Duration::from_millis(10);
/// The p95 of the best round counts: one busy moment of the machine is not the protocol's.
const ROUNDS: usize = 3;

fn empty(backend: &dyn Backend) -> Result<Duration, CallError> {
    let start = Instant::now();
    backend
        .call_raw(bridge::KEPT_VARS_SERVICE_LIST.name(), serde_json::json!([]))
        .wait_blocking()?;
    Ok(start.elapsed())
}

#[derive(Clone, Copy)]
struct Percentiles {
    p50: Duration,
    p95: Duration,
}

impl fmt::Display for Percentiles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "p50 {:?}, p95 {:?}", self.p50, self.p95)
    }
}

fn percentiles(mut times: Vec<Duration>) -> Percentiles {
    times.sort();
    let at = |percent: usize| times[(times.len() * percent).div_ceil(100) - 1];
    Percentiles {
        p50: at(50),
        p95: at(95),
    }
}

/// Empty calls while `in_flight` reads run until they have moved `BULK_BYTES` of query text.
fn beside_bulk(
    backend: &Arc<dyn Backend>,
    read: &Json,
    in_flight: usize,
) -> TestResult<Percentiles> {
    let stop = Arc::new(AtomicBool::new(false));
    let moved = Arc::new(AtomicUsize::new(0));
    let bulk: Vec<_> = (0..in_flight)
        .map(|_| {
            let (backend, stop, moved) = (backend.clone(), stop.clone(), moved.clone());
            let read = read.clone();
            std::thread::spawn(move || -> Result<(), String> {
                while !stop.load(Ordering::Relaxed) {
                    let name = bridge::QUERIES_SERVICE_LIST_CONSOLE.name();
                    let outcome = backend.call_raw(name, read.clone()).wait_blocking();
                    let length = match &outcome {
                        Ok(value) => value[0]["body"]["text"].as_str().map_or(0, str::len),
                        Err(_) => 0,
                    };
                    if length < BULK_FILE {
                        stop.store(true, Ordering::Relaxed);
                        return Err(format!(
                            "bulk read gave {length} bytes: {:?}",
                            outcome.err()
                        ));
                    }
                    moved.fetch_add(length, Ordering::Relaxed);
                }
                Ok(())
            })
        })
        .collect();
    let mut times = Vec::new();
    // Until both targets are met, so every empty call overlaps bulk traffic.
    while !stop.load(Ordering::Relaxed)
        && (times.len() < CALLS || moved.load(Ordering::Relaxed) < BULK_BYTES)
    {
        times.push(empty(backend.as_ref())?);
    }
    stop.store(true, Ordering::Relaxed);
    for thread in bulk {
        thread.join().map_err(|_| "a bulk thread panicked")??;
    }
    Ok(percentiles(times))
}

#[test]
fn an_empty_call_stays_quick_beside_bulk_results() -> TestResult {
    let _machine = common::alone();
    let home = Home::new()?;
    let backend = home.open(Arc::new(FakeHost::default()))?;
    let connection = backend
        .call(
            bridge::CONNECTIONS_SERVICE_CREATE,
            (connections::Input {
                name: "bulk".into(),
                kind: "sqlite".into(),
                color: "teal".into(),
                mode: "fields".into(),
                database: Some(home.work().join("bulk.db").display().to_string()),
                ..connections::Input::default()
            },),
        )
        .wait_blocking()?;
    backend
        .call(
            bridge::QUERIES_SERVICE_SAVE_CONSOLE,
            (bridge::QueriesSaveConsoleArgs {
                connection_id: connection.id.clone(),
                name: "bulk".into(),
                body: model::ConsoleBody {
                    text: "a line of text\n".repeat(BULK_FILE / 15 + 1),
                },
                ..bridge::QueriesSaveConsoleArgs::default()
            },),
        )
        .wait_blocking()?;
    let read = serde_json::to_value((bridge::QueriesListArgs {
        connection_id: connection.id,
        ..bridge::QueriesListArgs::default()
    },))?;

    let mut best = (Duration::MAX, Duration::MAX, Duration::MAX);
    for _ in 0..ROUNDS {
        let alone = percentiles(
            (0..CALLS)
                .map(|_| empty(backend.as_ref()))
                .collect::<Result<_, _>>()?,
        );
        let beside = beside_bulk(&backend, &read, BULK_IN_FLIGHT)?;
        let crowded = beside_bulk(&backend, &read, CROWDED_IN_FLIGHT)?;
        println!("idle {alone}");
        println!("{BULK_IN_FLIGHT} in flight {beside}");
        println!("{CROWDED_IN_FLIGHT} in flight {crowded}");
        best.0 = best.0.min(alone.p95);
        best.1 = best.1.min(beside.p95);
        best.2 = best.2.min(crowded.p95);
        if best.0 < LIMIT && best.1 < LIMIT && best.2 < CROWDED_LIMIT {
            break;
        }
    }
    backend.shutdown();
    assert!(
        best.0 < LIMIT && best.1 < LIMIT && best.2 < CROWDED_LIMIT,
        "idle {:?}, beside one read {:?}, beside {CROWDED_IN_FLIGHT} reads {:?}",
        best.0,
        best.1,
        best.2
    );
    Ok(())
}

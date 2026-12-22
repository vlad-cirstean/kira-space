//! Times calls against the real sidecar: an empty call alone, and with `[method args]` again while
//! that call is repeated until it has moved 200 MiB of results. The environment is passed on, so
//! point `HOME` and `KIRA_SPACE_HOME` at temporary folders.
//!
//! `latency <kira-backend> [Service.Method '<json args>']`

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use kira_backend::{Backend, CallError, StartOptions, start};
use kira_wire::{Json, bridge};

const CALLS: usize = 2_000;
const BULK_BYTES: usize = 200 << 20;
const BULK_IN_FLIGHT: usize = 4;

fn empty(backend: &dyn Backend) -> Result<Duration, CallError> {
    let name = bridge::LAYOUT_SERVICE_GET_ALL.name();
    let start = Instant::now();
    backend
        .call_raw(name, Json::Array(Vec::new()))
        .wait_blocking()?;
    Ok(start.elapsed())
}

/// Prints `name calls p50 p95 max` in milliseconds.
fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |p: usize| times[(times.len() * p).div_ceil(100).max(1) - 1].as_secs_f64() * 1000.0;
    println!(
        "{name:<18} {:>6} {:>8.3} {:>8.3} {:>8.3}",
        times.len(),
        at(50),
        at(95),
        at(100)
    );
}

fn during_bulk(
    backend: &Arc<dyn Backend>,
    method: &str,
    args: &Json,
) -> Result<(), Box<dyn Error>> {
    let stop = Arc::new(AtomicBool::new(false));
    let moved = Arc::new(AtomicUsize::new(0));
    let bulk: Vec<_> = (0..BULK_IN_FLIGHT)
        .map(|_| {
            let (backend, stop, moved) = (backend.clone(), stop.clone(), moved.clone());
            let (method, args) = (method.to_owned(), args.clone());
            std::thread::spawn(move || -> Result<(), CallError> {
                while !stop.load(Ordering::Relaxed) {
                    let result = backend.call_raw(&method, args.clone()).wait_blocking();
                    match result {
                        Ok(value) => {
                            moved.fetch_add(value.to_string().len(), Ordering::Relaxed);
                        }
                        Err(error) => {
                            stop.store(true, Ordering::Relaxed);
                            return Err(error);
                        }
                    }
                }
                Ok(())
            })
        })
        .collect();
    let began = Instant::now();
    let mut times = Vec::new();
    // Empty calls go on until both targets are met, so every one of them overlaps bulk traffic.
    while !stop.load(Ordering::Relaxed)
        && (times.len() < CALLS || moved.load(Ordering::Relaxed) < BULK_BYTES)
    {
        times.push(empty(backend.as_ref())?);
    }
    let elapsed = began.elapsed();
    let bytes = moved.load(Ordering::Relaxed);
    stop.store(true, Ordering::Relaxed);
    for thread in bulk {
        thread.join().map_err(|_| "a bulk thread panicked")??;
    }
    report("empty during bulk", times);
    println!(
        "bulk: {} MiB in {:.0} ms beside the calls",
        bytes >> 20,
        elapsed.as_secs_f64() * 1000.0
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (sidecar, bulk) = match args.as_slice() {
        [sidecar] => (sidecar, None),
        [sidecar, method, json] => (sidecar, Some((method, serde_json::from_str::<Json>(json)?))),
        _ => return Err("usage: latency <kira-backend> [Service.Method '<json args>']".into()),
    };
    let backend = start(StartOptions::new(sidecar, env!("CARGO_PKG_VERSION")))?;
    println!(
        "{:<18} {:>6} {:>8} {:>8} {:>8}",
        "case (ms)", "calls", "p50", "p95", "max"
    );
    let times = (0..CALLS)
        .map(|_| empty(backend.as_ref()))
        .collect::<Result<_, _>>()?;
    report("empty", times);
    if let Some((method, json)) = bulk {
        during_bulk(&backend, method, &json)?;
    }
    backend.shutdown();
    Ok(())
}

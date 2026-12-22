//! Measures calls from the UI thread to `gridsidecar -stdio`: one writer and one reader thread,
//! replies awaited on the foreground executor. Every reply payload is checked.
//!
//! `stdio_probe <gridsidecar> <db> <rows>` runs all cases. `--hold` is the client that gets killed.

// A measuring probe: any failure aborts the run.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::let_underscore_must_use
)]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::AsyncApp;
use serde_json::{Value, json};

const LANE_RAW: u8 = 1;
const MORE: u8 = 0x80;
const CALLS: usize = 2_000;
const BIG_CALLS: usize = 50;
const PAGE: usize = 1_000;
const BULK_BYTES: u64 = 200 << 20;
const BULK_REPLY: usize = 1 << 20;
const BULK_IN_FLIGHT: usize = 4;
const WATCHDOG: Duration = Duration::from_secs(300);
const TABLE: &str = "database:main/table:rows";

struct Reply {
    raw: bool,
    payload: Vec<u8>,
}

type Pending = Arc<Mutex<HashMap<u64, async_channel::Sender<Reply>>>>;

#[derive(Clone)]
struct Client {
    out: async_channel::Sender<Vec<u8>>,
    pending: Pending,
    next: Arc<AtomicU64>,
}

fn uvarint(mut v: u64, to: &mut Vec<u8>) {
    while v >= 0x80 {
        to.push(v as u8 | 0x80);
        v >>= 7;
    }
    to.push(v as u8);
}

fn read_uvarint(from: &mut impl Read) -> std::io::Result<u64> {
    let (mut v, mut shift) = (0u64, 0);
    loop {
        let mut byte = [0];
        from.read_exact(&mut byte)?;
        v |= u64::from(byte[0] & 0x7f) << shift;
        if byte[0] < 0x80 {
            return Ok(v);
        }
        shift += 7;
    }
}

fn write_loop(mut stdin: ChildStdin, frames: async_channel::Receiver<Vec<u8>>) {
    while let Ok(frame) = frames.recv_blocking() {
        if stdin
            .write_all(&frame)
            .and_then(|()| stdin.flush())
            .is_err()
        {
            return;
        }
    }
}

fn read_loop(stdout: ChildStdout, pending: Pending) {
    let mut from = BufReader::with_capacity(128 << 10, stdout);
    let mut parts: HashMap<u64, Vec<u8>> = HashMap::new();
    while !matches!(from.fill_buf(), Ok([]) | Err(_)) {
        let length = read_uvarint(&mut from).expect("frame length") as usize;
        let mut lane = [0];
        from.read_exact(&mut lane).expect("lane");
        let id = read_uvarint(&mut from).expect("call id");
        let mut id_bytes = Vec::new();
        uvarint(id, &mut id_bytes);
        let size = length - 1 - id_bytes.len();
        let buffer = parts.entry(id).or_default();
        let start = buffer.len();
        buffer.resize(start + size, 0);
        from.read_exact(&mut buffer[start..]).expect("payload");
        if lane[0] & MORE != 0 {
            continue;
        }
        let payload = parts.remove(&id).unwrap_or_default();
        let to = pending
            .lock()
            .unwrap()
            .remove(&id)
            .unwrap_or_else(|| panic!("reply for unknown call {id}"));
        let _ = to.try_send(Reply {
            raw: lane[0] == LANE_RAW,
            payload,
        });
    }
}

impl Client {
    fn start(sidecar: &str, db: &str) -> (Self, Child) {
        let mut child = Command::new(sidecar)
            .args(["-db", db, "-stdio"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the sidecar");
        let (out, frames) = async_channel::unbounded();
        let stdin = child.stdin.take().expect("stdin");
        let stdout = child.stdout.take().expect("stdout");
        let pending = Pending::default();
        let replies = pending.clone();
        std::thread::spawn(move || write_loop(stdin, frames));
        std::thread::spawn(move || read_loop(stdout, replies));
        let client = Self {
            out,
            pending,
            next: Arc::new(AtomicU64::new(1)),
        };
        (client, child)
    }

    /// Sends the request `body` builds from its call id.
    fn send(&self, body: impl FnOnce(u64) -> Value) -> (u64, async_channel::Receiver<Reply>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = async_channel::bounded(1);
        self.pending.lock().unwrap().insert(id, tx);
        let payload = serde_json::to_vec(&body(id)).expect("encode");
        let mut head = vec![0];
        uvarint(id, &mut head);
        let mut frame = Vec::new();
        uvarint((head.len() + payload.len()) as u64, &mut frame);
        frame.extend_from_slice(&head);
        frame.extend_from_slice(&payload);
        self.out.send_blocking(frame).expect("writer gone");
        (id, rx)
    }
}

async fn reply(rx: async_channel::Receiver<Reply>) -> Reply {
    rx.recv().await.expect("reply lost")
}

async fn ping(client: &Client) -> Duration {
    let start = Instant::now();
    let (_, rx) = client.send(|_| json!({ "op": "ping" }));
    let got = reply(rx).await;
    let took = start.elapsed();
    assert!(!got.raw && got.payload == br#"{"ok":true}"#, "ping reply");
    took
}

async fn count(client: &Client, rows: usize) -> Duration {
    let start = Instant::now();
    let (_, rx) =
        client.send(|_| json!({ "op": "count", "count": { "path": TABLE, "refresh": true } }));
    let got = reply(rx).await;
    let took = start.elapsed();
    let body: Value = serde_json::from_slice(&got.payload).expect("count reply");
    assert_eq!(body["value"].as_u64(), Some(rows as u64), "{body}");
    took
}

/// Time on the UI thread, and Go's own.
async fn page(client: &Client, offset: usize) -> (Duration, Duration) {
    let start = Instant::now();
    let (_, rx) = client.send(|_| {
        json!({ "op": "read", "read": {
            "path": TABLE, "pageSize": PAGE, "cursor": { "mode": "offset", "offset": offset },
        } })
    });
    let got = reply(rx).await;
    let took = start.elapsed();
    assert!(
        got.raw,
        "page reply: {}",
        String::from_utf8_lossy(&got.payload)
    );
    let go = u64::from_be_bytes(got.payload[..8].try_into().expect("time"));
    let body: Value = serde_json::from_slice(&got.payload[8..]).expect("page");
    let page = &body["page"];
    assert_eq!(page["Position"]["offset"].as_u64(), Some(offset as u64));
    assert_eq!(body["source"], "server", "a cached page was measured");
    // Column 0 is the id: its cumulative text lengths pin which rows these are.
    let mut end = 0;
    let want: Vec<u64> = std::iter::once(0)
        .chain((offset + 1..=offset + PAGE).map(|id| {
            end += id.to_string().len() as u64;
            end
        }))
        .collect();
    let offsets: Vec<u64> = page["Chunks"][0]["Offsets"]
        .as_array()
        .expect("offsets")
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    assert_eq!(offsets, want, "rows of page {offset}");
    (took, Duration::from_micros(go))
}

fn check_blob(got: &Reply, id: u64, size: usize) {
    assert!(got.raw && got.payload.len() == size, "blob {id} size");
    let table: Vec<u8> = (0..256).map(|i| (i as u64 + id) as u8).collect();
    let (chunks, tail) = got.payload.as_chunks::<256>();
    assert!(
        chunks.iter().all(|c| c[..] == table[..]),
        "blob {id} content"
    );
    assert!(table.starts_with(tail), "blob {id} tail");
}

async fn blob(client: &Client, size: usize) -> Duration {
    let start = Instant::now();
    let (id, rx) = client.send(|_| json!({ "op": "blob", "size": size }));
    let got = reply(rx).await;
    let took = start.elapsed();
    check_blob(&got, id, size);
    took
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Prints `name calls p50 p95 max` in milliseconds.
fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |p: usize| ms(times[(times.len() * p).div_ceil(100).max(1) - 1]);
    println!(
        "{name:<22} {:>5} {:>8.3} {:>8.3} {:>8.3}",
        times.len(),
        at(50),
        at(95),
        at(100)
    );
}

async fn during_bulk(client: &Client, cx: &mut AsyncApp) {
    let stop = Arc::new(AtomicBool::new(false));
    let bytes = Arc::new(AtomicU64::new(0));
    let bulk: Vec<_> = (0..BULK_IN_FLIGHT)
        .map(|_| {
            let (client, stop, bytes) = (client.clone(), stop.clone(), bytes.clone());
            cx.spawn(async move |cx| {
                while !stop.load(Ordering::Relaxed) {
                    let (id, rx) = client.send(|_| json!({ "op": "blob", "size": BULK_REPLY }));
                    let got = reply(rx).await;
                    bytes.fetch_add(got.payload.len() as u64, Ordering::Relaxed);
                    // Checked off the UI thread, as a real page would be decoded there.
                    cx.background_executor()
                        .spawn(async move { check_blob(&got, id, BULK_REPLY) })
                        .await;
                }
            })
        })
        .collect();
    let start = Instant::now();
    let mut times = Vec::new();
    // Pings go on until both targets are met, so every one of them overlaps bulk traffic.
    while times.len() < CALLS || bytes.load(Ordering::Relaxed) < BULK_BYTES {
        times.push(ping(client).await);
    }
    let elapsed = start.elapsed();
    let moved = bytes.load(Ordering::Relaxed);
    stop.store(true, Ordering::Relaxed);
    for task in bulk {
        task.await;
    }
    report("empty during bulk", times);
    println!(
        "bulk: {} MiB in {:.0} ms beside the pings",
        moved >> 20,
        ms(elapsed)
    );
}

async fn cases(client: &Client, rows: usize, cx: &mut AsyncApp) {
    println!(
        "{:<22} {:>5} {:>8} {:>8} {:>8}",
        "case (ms)", "calls", "p50", "p95", "max"
    );
    let mut times = Vec::new();
    for _ in 0..CALLS {
        times.push(ping(client).await);
    }
    report("empty", times);
    let mut times = Vec::new();
    for _ in 0..CALLS {
        times.push(count(client, rows).await);
    }
    report("count", times);
    let (mut times, mut go) = (Vec::new(), Vec::new());
    for n in 0..BIG_CALLS {
        let (ui, own) = page(client, n * PAGE).await;
        times.push(ui);
        go.push(own);
    }
    report("page read, 1000 rows", times);
    report("  of which Go", go);
    for (name, size) in [("reply 64 KiB", 64 << 10), ("reply 1 MiB", 1 << 20)] {
        let mut times = Vec::new();
        for _ in 0..BIG_CALLS {
            times.push(blob(client, size).await);
        }
        report(name, times);
    }
    during_bulk(client, cx).await;
    assert!(
        client.pending.lock().unwrap().is_empty(),
        "calls unanswered"
    );
}

fn alive(pid: u32) -> bool {
    // A zombie has exited; it only waits for its new parent to collect it.
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rsplit_once(") ").map(|(_, rest)| !rest.starts_with('Z')))
        .unwrap_or(false)
}

/// Kills a client holding a sidecar and times how long the sidecar outlives it.
fn kill_case(sidecar: &str, db: &str, busy: bool) {
    let mut client = Command::new(std::env::current_exe().expect("own path"))
        .args(["--hold", sidecar, db, if busy { "busy" } else { "idle" }])
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the client to kill");
    let mut line = String::new();
    BufReader::new(client.stdout.take().expect("stdout"))
        .read_line(&mut line)
        .expect("child pid");
    let pid: u32 = line.trim().parse().expect("child pid");
    assert!(alive(pid), "sidecar not running");
    let start = Instant::now();
    client.kill().expect("kill");
    client.wait().expect("wait");
    while alive(pid) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(1));
    }
    let gone = !alive(pid);
    println!(
        "sidecar after client kill ({}): {} {:.0} ms",
        if busy { "during bulk" } else { "idle" },
        if gone {
            "exited in"
        } else {
            "STILL RUNNING after"
        },
        ms(start.elapsed())
    );
}

fn hold(sidecar: &str, db: &str, busy: bool) {
    let (client, child) = Client::start(sidecar, db);
    let (_, rx) = client.send(|_| json!({ "op": "ping" }));
    rx.recv_blocking().expect("ping");
    if busy {
        for _ in 0..200 {
            client.send(|_| json!({ "op": "blob", "size": BULK_REPLY }));
        }
    }
    println!("{}", child.id());
    std::thread::sleep(WATCHDOG);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (sidecar, db, rows) = match args.as_slice() {
        ["--hold", sidecar, db, mode] => return hold(sidecar, db, *mode == "busy"),
        [sidecar, db, rows] => (
            sidecar.to_string(),
            db.to_string(),
            rows.parse::<usize>().expect("rows"),
        ),
        _ => {
            eprintln!("usage: stdio_probe <gridsidecar> <db> <rows>");
            std::process::exit(2)
        }
    };
    std::thread::spawn(|| {
        std::thread::sleep(WATCHDOG);
        eprintln!("stdio_probe: no result after {WATCHDOG:?}, a reply was lost");
        std::process::exit(1);
    });
    gpui_platform::headless().run(move |cx| {
        cx.spawn(async move |cx| {
            let (client, _child) = Client::start(&sidecar, &db);
            cases(&client, rows, cx).await;
            kill_case(&sidecar, &db, false);
            kill_case(&sidecar, &db, true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

//! A slow log reader, and what dropping a stream closes.

mod common {
    pub mod engine;
    pub mod socket;
}

use std::time::Duration;

use bollard::query_parameters::LogsOptionsBuilder;
use common::engine::{local, remove, start};
use futures_util::StreamExt as _;

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .expect("status")
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
        .expect("VmRSS")
}

fn sockets() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .expect("fd")
        .filter_map(|e| std::fs::read_link(e.ok()?.path()).ok())
        .filter(|t| t.to_string_lossy().starts_with("socket:"))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_reader_holds_back_the_engine() {
    let engine = local().await;
    let name = start(
        &engine,
        "flood",
        &[
            "sh",
            "-c",
            "yes 0123456789012345678901234567890123456789012345678901234567890123",
        ],
    )
    .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let idle = sockets();
    let mut logs = engine.docker.logs(
        &name,
        Some(
            LogsOptionsBuilder::default()
                .stdout(true)
                .follow(true)
                .tail("all")
                .build(),
        ),
    );
    for _ in 0..100 {
        logs.next().await.expect("open").expect("line");
    }
    let before = rss_kib();
    let mut most = before;
    for i in 0..200 {
        logs.next().await.expect("open").expect("line");
        tokio::time::sleep(Duration::from_millis(20)).await;
        if i % 20 == 0 {
            most = most.max(rss_kib());
        }
    }
    most = most.max(rss_kib());
    println!("RSS with a slow reader: {before} KiB at start, {most} KiB at most");
    assert!(most - before < 8 * 1024, "reader buffers the flood");
    let open = sockets();
    drop(logs);
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!(
        "sockets: {idle} idle, {open} streaming, {} dropped",
        sockets()
    );
    // The stream may run on a pooled connection, so idle and open counts can match.
    assert!(sockets() < open, "dropped stream keeps its socket");
    remove(&engine, &name).await;
}

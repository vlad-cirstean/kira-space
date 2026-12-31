//! Throughput against Go to Go on one machine. Run alone, in release:
//! `build-gate.sh batch <binary> --ignored --nocapture --test-threads=1`.

mod common;

use std::process::Stdio;
use std::time::Instant;

use common::*;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const MIB: usize = 1024;

/// Two Go processes: upload and download seconds.
async fn go_to_go() -> (f64, f64) {
    let path = std::env::temp_dir().join(format!("mux-bench-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut server = Command::new(peer_binary())
        .arg("-sock")
        .arg(&path)
        .args(["-listen", "-role", "server"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("server");
    let mut lines = BufReader::new(server.stdout.take().expect("stdout")).lines();
    assert_eq!(
        lines.next_line().await.expect("line").as_deref(),
        Some("listening")
    );
    let client = Command::new(peer_binary())
        .arg("-sock")
        .arg(&path)
        .args(["-role", "client", "-bench", &MIB.to_string()])
        .output()
        .await
        .expect("client");
    assert!(client.status.success(), "{client:?}");
    let out = String::from_utf8_lossy(&client.stdout);
    let mut t = out
        .split_whitespace()
        .map(|v| v.parse::<f64>().expect("seconds"));
    (t.next().expect("up"), t.next().expect("down"))
}

async fn rust_to_go(client: bool) -> (f64, f64) {
    let (side, _peer) = connect(client, &[]).await;
    let _control = Control::new(&side, client).await;
    let size = MIB << 20;

    let start = Instant::now();
    let mut s = side.open().await.expect("open");
    s.write_all(b"sink\n").await.expect("header");
    send(&mut s, size).await.expect("send");
    s.close_write().await.expect("close");
    read_all(&mut s).await.expect("reply");
    let up = start.elapsed().as_secs_f64();

    let start = Instant::now();
    let mut s = side.open().await.expect("open");
    s.write_all(format!("source {size}\n").as_bytes())
        .await
        .expect("header");
    let mut buf = vec![0u8; 64 << 10];
    let mut total = 0;
    loop {
        let n = s.read(&mut buf).await.expect("read");
        if n == 0 {
            break;
        }
        total += n;
    }
    assert_eq!(total, size);
    (up, start.elapsed().as_secs_f64())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "timing: runs alone"]
async fn throughput() {
    for round in 0..3 {
        let go = go_to_go().await;
        let client = rust_to_go(true).await;
        let server = rust_to_go(false).await;
        println!(
            "round {round}, {MIB} MiB: go-go up {:.2}s down {:.2}s; rust client up {:.2}s down {:.2}s; rust server up {:.2}s down {:.2}s",
            go.0, go.1, client.0, client.1, server.0, server.1
        );
        for (name, ours, theirs) in [
            ("client up", client.0, go.0),
            ("client down", client.1, go.1),
            ("server up", server.0, go.0),
            ("server down", server.1, go.1),
        ] {
            assert!(
                ours <= 2.0 * theirs,
                "{name}: {ours:.2}s against {theirs:.2}s"
            );
        }
    }
}

use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;

use kira_runner_proto::Driver;
use kira_runner_proto::mux::{Config, Session, Stream};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::process::Child;

use super::peer::peer;

pub(crate) fn side(conn: UnixStream, client: bool) -> Arc<Session> {
    let config = Config::default();
    driven(if client {
        Session::client(conn, config)
    } else {
        Session::server(conn, config)
    })
}

/// Runs a session's driver as a task of the test.
pub(crate) fn driven((session, driver): (Session, Driver)) -> Arc<Session> {
    tokio::spawn(driver);
    Arc::new(session)
}

fn socket_path() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::env::temp_dir().join(format!("mux-{}-{n}.sock", std::process::id()))
}

/// Starts the Go peer in the role opposite to `client` and returns it with the Rust session.
pub(crate) async fn connect(client: bool, extra: &[&str]) -> (Arc<Session>, Child) {
    let (conn, child) = dial(client, extra).await;
    (side(conn, client), child)
}

/// The Go peer in the role opposite to `client`, and the raw link to it.
pub(crate) async fn dial(client: bool, extra: &[&str]) -> (UnixStream, Child) {
    let path = socket_path();
    std::fs::remove_file(&path).ok();
    let listener = UnixListener::bind(&path).expect("bind");
    let child = peer(&path)
        .await
        .args(["-role", if client { "server" } else { "client" }])
        .args(extra)
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn muxpeer");
    let (conn, _) = listener.accept().await.expect("accept");
    std::fs::remove_file(&path).ok();
    (conn, child)
}

/// The client opens the first stream, so the Rust side opens it as client and accepts it
/// as server.
pub(crate) async fn control_stream(side: &Session, client: bool) -> Stream {
    let stream = if client {
        side.open()
    } else {
        side.accept().await
    };
    stream.expect("control stream")
}

fn block() -> Vec<u8> {
    let mut b = vec![0u8; 64 << 10];
    let mut x: u32 = 2_463_534_242;
    for v in b.iter_mut() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *v = x as u8;
    }
    b
}

/// Writes the same bytes the Go peer's `send` does and returns their checksum.
pub(crate) async fn send(stream: &mut Stream, size: usize) -> io::Result<String> {
    let mut buf = block();
    let mut hash = Sha256::new();
    let mut left = size;
    let mut i = 0u64;
    while left > 0 {
        buf[..8].copy_from_slice(&i.to_le_bytes());
        let n = left.min(buf.len());
        hash.update(&buf[..n]);
        stream.write_all(&buf[..n]).await?;
        left -= n;
        i += 1;
    }
    Ok(hex(&hash.finalize()))
}

pub(crate) async fn read_all(stream: &mut Stream) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; 64 << 10];
    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&buf[..n]);
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

//! The Rust side under test behind one interface, and the Go peer it talks to.

#![allow(dead_code)]

use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::process::{Child, Command};
use trial_mux::{Config, Session, Stream as OStream};

pub type Fut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One multiplexed stream. `close_write` is a half-close where the library has one.
pub trait Duplex: Send {
    fn id(&self) -> u32;
    fn read<'a>(&'a mut self, buf: &'a mut [u8]) -> Fut<'a, io::Result<usize>>;
    fn write_all<'a>(&'a mut self, data: &'a [u8]) -> Fut<'a, io::Result<()>>;
    fn close_write(&mut self) -> Fut<'_, io::Result<()>>;
}

pub type Stream = Box<dyn Duplex>;

pub trait Side: Send + Sync {
    fn open(&self) -> Fut<'_, io::Result<Stream>>;
    fn accept(&self) -> Fut<'_, io::Result<Stream>>;
    fn is_closed(&self) -> bool;
}

pub async fn side(conn: UnixStream, client: bool) -> Arc<dyn Side> {
    let config = Config::default();
    Arc::new(Own(if client {
        Session::client(conn, config)
    } else {
        Session::server(conn, config)
    }))
}

struct Own(Session);

impl Side for Own {
    fn open(&self) -> Fut<'_, io::Result<Stream>> {
        Box::pin(async move { Ok(Box::new(O(self.0.open()?)) as Stream) })
    }
    fn accept(&self) -> Fut<'_, io::Result<Stream>> {
        Box::pin(async move { Ok(Box::new(O(self.0.accept().await?)) as Stream) })
    }
    fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}

struct O(OStream);

impl Duplex for O {
    fn id(&self) -> u32 {
        self.0.id()
    }
    fn read<'a>(&'a mut self, buf: &'a mut [u8]) -> Fut<'a, io::Result<usize>> {
        Box::pin(async move { self.0.read(buf).await })
    }
    fn write_all<'a>(&'a mut self, data: &'a [u8]) -> Fut<'a, io::Result<()>> {
        Box::pin(async move { self.0.write_all(data).await })
    }
    fn close_write(&mut self) -> Fut<'_, io::Result<()>> {
        Box::pin(async move { self.0.shutdown().await })
    }
}

/// Builds the Go peer once per test process.
pub fn peer_binary() -> &'static PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("muxpeer");
        let tmp = out.with_extension(std::process::id().to_string());
        let status = std::process::Command::new("go")
            .args(["build", "-o"])
            .arg(&tmp)
            .arg("../muxpeer")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .expect("go build");
        assert!(status.success(), "go build muxpeer");
        std::fs::rename(&tmp, &out).expect("rename muxpeer");
        out
    })
}

fn socket_path() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::env::temp_dir().join(format!("mux-{}-{n}.sock", std::process::id()))
}

/// Starts the Go peer in the role opposite to `client` and returns it with the Rust session.
pub async fn connect(client: bool, extra: &[&str]) -> (Arc<dyn Side>, Child) {
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind");
    let child = Command::new(peer_binary())
        .arg("-sock")
        .arg(&path)
        .args(["-role", if client { "server" } else { "client" }])
        .args(extra)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("spawn muxpeer");
    let (conn, _) = listener.accept().await.expect("accept");
    let _ = std::fs::remove_file(&path);
    (side(conn, client).await, child)
}

/// The control stream: one line per command and per reply.
pub struct Control {
    stream: Stream,
    pending: Vec<u8>,
}

impl Control {
    /// The client opens the first stream, so the Rust side opens it as client and accepts it
    /// as server.
    pub async fn new(side: &Arc<dyn Side>, client: bool) -> Self {
        let stream = if client {
            side.open().await
        } else {
            side.accept().await
        };
        Control {
            stream: stream.expect("control stream"),
            pending: Vec::new(),
        }
    }

    pub async fn send(&mut self, line: &str) {
        let line = format!("{line}\n");
        self.stream
            .write_all(line.as_bytes())
            .await
            .expect("control write");
    }

    pub async fn line(&mut self) -> String {
        loop {
            if let Some(end) = self.pending.iter().position(|&b| b == b'\n') {
                let line = String::from_utf8_lossy(&self.pending[..end]).into_owned();
                self.pending.drain(..=end);
                return line;
            }
            let mut buf = [0u8; 4096];
            let n = self.stream.read(&mut buf).await.expect("control read");
            assert!(n > 0, "control stream ended");
            self.pending.extend_from_slice(&buf[..n]);
        }
    }

    pub async fn call(&mut self, command: &str) -> String {
        self.send(command).await;
        self.line().await
    }

    pub async fn ping(&mut self) -> Duration {
        let start = std::time::Instant::now();
        assert_eq!(self.call("ping").await, "pong");
        start.elapsed()
    }
}

pub fn block() -> Vec<u8> {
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
pub async fn send(stream: &mut Stream, size: usize) -> io::Result<String> {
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

/// Reads to end of stream and returns the length and checksum.
pub async fn drain(stream: &mut Stream) -> io::Result<(usize, String)> {
    let mut buf = vec![0u8; 64 << 10];
    let mut hash = Sha256::new();
    let mut total = 0;
    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 {
            return Ok((total, hex(&hash.finalize())));
        }
        hash.update(&buf[..n]);
        total += n;
    }
}

pub async fn read_all(stream: &mut Stream) -> io::Result<Vec<u8>> {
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

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Waits until the session reports closed.
pub async fn ended(side: &Arc<dyn Side>) {
    while !side.is_closed() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

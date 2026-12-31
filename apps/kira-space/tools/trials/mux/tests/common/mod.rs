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
use tokio::net::{UnixListener, UnixStream};
use tokio::process::{Child, Command};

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

/// `TRIAL_MUX_IMPL` picks the Rust side: `smux2` (default), `tokilake` or `smux_rust`.
pub async fn side(conn: UnixStream, client: bool) -> Arc<dyn Side> {
    match std::env::var("TRIAL_MUX_IMPL").as_deref() {
        Ok("tokilake") => tokilake::connect(conn, client),
        Ok("smux_rust") => smux_rust_side::connect(conn, client).await,
        _ => own::connect(conn, client),
    }
}

pub mod own {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use trial_mux::{Config, Session, Stream as OStream};

    pub struct Own(pub Session);

    pub fn connect(conn: UnixStream, client: bool) -> Arc<dyn Side> {
        let config = Config::default();
        Arc::new(Own(if client {
            Session::client(conn, config)
        } else {
            Session::server(conn, config)
        }))
    }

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
}

mod tokilake {
    use super::*;
    use tokilake_smux::{Config, Session, Stream as TStream};
    use tokio::io::AsyncReadExt;
    use tokio::sync::{Mutex, mpsc, oneshot};

    type OpenReply = oneshot::Sender<Option<TStream>>;

    // Session::open and accept both take &mut, so one task owns the session.
    struct Tokilake {
        opens: mpsc::Sender<OpenReply>,
        accepts: Mutex<mpsc::Receiver<TStream>>,
        closed: Arc<std::sync::atomic::AtomicBool>,
    }

    pub fn connect(conn: UnixStream, client: bool) -> Arc<dyn Side> {
        let config = Config {
            version: 2,
            keep_alive_disabled: false,
            keep_alive_interval: Duration::from_secs(10),
            keep_alive_timeout: Duration::from_secs(30),
            max_frame_size: 32 << 10,
            max_receive_buffer: 4 << 20,
            max_stream_buffer: 256 << 10,
        };
        let mut session = if client {
            Session::client(conn, config)
        } else {
            Session::server(conn, config)
        };
        let (opens, mut open_rx) = mpsc::channel::<OpenReply>(1024);
        let (accept_tx, accepts) = mpsc::channel(1024);
        let closed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = closed.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            loop {
                tokio::select! {
                    reply = open_rx.recv() => match reply {
                        Some(reply) => { let _ = reply.send(session.open().await); }
                        None => break,
                    },
                    stream = session.accept() => match stream {
                        Some(stream) => { let _ = accept_tx.send(stream).await; }
                        None => break,
                    },
                    _ = tick.tick() => if session.is_closed() { break },
                }
            }
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        Arc::new(Tokilake {
            opens,
            accepts: Mutex::new(accepts),
            closed,
        })
    }

    fn gone() -> io::Error {
        io::ErrorKind::BrokenPipe.into()
    }

    impl Side for Tokilake {
        fn open(&self) -> Fut<'_, io::Result<Stream>> {
            Box::pin(async move {
                let (tx, rx) = oneshot::channel();
                self.opens.send(tx).await.map_err(|_| gone())?;
                let s = rx.await.map_err(|_| gone())?.ok_or_else(gone)?;
                Ok(Box::new(T(s)) as Stream)
            })
        }

        fn accept(&self) -> Fut<'_, io::Result<Stream>> {
            Box::pin(async move {
                let s = self.accepts.lock().await.recv().await.ok_or_else(gone)?;
                Ok(Box::new(T(s)) as Stream)
            })
        }

        fn is_closed(&self) -> bool {
            self.closed.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    struct T(TStream);

    impl Duplex for T {
        fn id(&self) -> u32 {
            self.0.id()
        }
        fn read<'a>(&'a mut self, buf: &'a mut [u8]) -> Fut<'a, io::Result<usize>> {
            Box::pin(async move { AsyncReadExt::read(&mut self.0, buf).await })
        }
        fn write_all<'a>(&'a mut self, data: &'a [u8]) -> Fut<'a, io::Result<()>> {
            Box::pin(self.0.write_all(data))
        }
        fn close_write(&mut self) -> Fut<'_, io::Result<()>> {
            Box::pin(self.0.close())
        }
    }
}

mod smux_rust_side {
    use super::*;
    use smux_rust::{Config, Session, Stream as RStream};

    struct SmuxRust(Arc<Session>);

    pub async fn connect(conn: UnixStream, client: bool) -> Arc<dyn Side> {
        let config = Config {
            version: 2,
            keep_alive_disabled: false,
            keep_alive_interval: Duration::from_secs(10),
            keep_alive_timeout: Duration::from_secs(30),
            max_frame_size: 32 << 10,
            max_receive_buffer: 4 << 20,
            max_stream_buffer: 256 << 10,
        };
        let conn = Box::new(conn);
        let session = if client {
            smux_rust::client(conn, Some(config)).await
        } else {
            smux_rust::server(conn, Some(config)).await
        };
        Arc::new(SmuxRust(session.expect("smux_rust session")))
    }

    fn failed(e: smux_rust::SmuxError) -> io::Error {
        io::Error::other(e.to_string())
    }

    impl Side for SmuxRust {
        fn open(&self) -> Fut<'_, io::Result<Stream>> {
            Box::pin(async move {
                let s = self.0.open_stream().await.map_err(failed)?;
                Ok(Box::new(R(s)) as Stream)
            })
        }
        fn accept(&self) -> Fut<'_, io::Result<Stream>> {
            Box::pin(async move {
                let s = self.0.accept_stream().await.map_err(failed)?;
                Ok(Box::new(R(s)) as Stream)
            })
        }
        fn is_closed(&self) -> bool {
            self.0.is_closed()
        }
    }

    struct R(RStream);

    impl Duplex for R {
        fn id(&self) -> u32 {
            self.0.id()
        }
        fn read<'a>(&'a mut self, buf: &'a mut [u8]) -> Fut<'a, io::Result<usize>> {
            Box::pin(self.0.read(buf))
        }
        fn write_all<'a>(&'a mut self, data: &'a [u8]) -> Fut<'a, io::Result<()>> {
            Box::pin(self.0.write_all(data))
        }
        // The library has no half-close: closing marks the whole stream dead.
        fn close_write(&mut self) -> Fut<'_, io::Result<()>> {
            Box::pin(self.0.close())
        }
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

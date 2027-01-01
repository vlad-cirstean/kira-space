//! A daemon's sessions on a state folder, and an attach stream read into memory.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use kira_base::sync::{lock, unpoisoned};
use kira_runner_daemon::attach::AttachError;
use kira_runner_daemon::config::{ChildEnv, Config};
use kira_runner_daemon::manager::Manager;
use kira_runner_daemon::runtime::{Spawner, Starter};
use kira_runner_daemon::session::Session;
use kira_runner_journal::{File, Fs, Kind, Open, OsFs};
use kira_runner_proto::message::{Message, Record, SpawnSpec};
use kira_runner_proto::read_frame;
use tokio::io::duplex;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub(crate) const LIMIT: Duration = Duration::from_secs(30);

pub(crate) struct Bed {
    pub(crate) manager: Manager,
    spawner: Spawner,
}

impl Bed {
    pub(crate) fn new(state: &Path, change: impl FnOnce(&mut Config)) -> Self {
        let mut config = Config::new(state.to_owned(), "test".to_owned());
        config.drain_grace = Duration::from_millis(500);
        config.probe_shell = false;
        change(&mut config);
        let config = Arc::new(config);
        let spawner = Spawner::new(Handle::current());
        let starter = Arc::new(Starter::new(Handle::current()).expect("start thread"));
        let env = Arc::new(ChildEnv::new(&config, spawner.token().clone()));
        let manager =
            Manager::open(config, spawner.clone(), starter, env).expect("the sessions open");
        Self { manager, spawner }
    }

    pub(crate) async fn start(&self, spec: SpawnSpec) -> Arc<Session> {
        let (session, created) = self.manager.create(spec).await.expect("spawn");
        assert!(created, "the session existed");
        session
    }

    pub(crate) async fn close(self) {
        within(self.manager.close()).await;
        within(self.spawner.stop()).await;
    }
}

pub(crate) async fn within<F: Future>(work: F) -> F::Output {
    tokio::time::timeout(LIMIT, work).await.expect("in time")
}

/// Polls until `done` holds.
pub(crate) async fn until(mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < LIMIT, "never happened");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

pub(crate) fn sh(id: &str, mode: &str, script: &str) -> SpawnSpec {
    SpawnSpec {
        session: id.to_owned(),
        mode: mode.to_owned(),
        argv: ["sh", "-c", script].map(str::to_owned).to_vec(),
        ..SpawnSpec::default()
    }
}

#[derive(Default)]
pub(crate) struct Got {
    pub(crate) records: Vec<Record>,
    pub(crate) detached: String,
}

pub(crate) struct Run {
    pub(crate) stop: CancellationToken,
    pub(crate) got: Arc<Mutex<Got>>,
    stream: JoinHandle<Result<(), AttachError>>,
    reader: JoinHandle<()>,
}

impl Run {
    pub(crate) fn records(&self) -> Vec<Record> {
        lock(&self.got).records.clone()
    }

    pub(crate) fn ended(&self) -> bool {
        self.stream.is_finished()
    }

    /// Waits for the stream to end and returns what it carried.
    pub(crate) async fn finish(self) -> (Vec<Record>, String, Result<(), AttachError>) {
        let result = within(self.stream).await.expect("the stream task");
        within(self.reader).await.expect("the reader task");
        let got = std::mem::take(&mut *lock(&self.got));
        (got.records, got.detached, result)
    }
}

pub(crate) fn attach_as(session: &Arc<Session>, from: u64, owner: &str, generation: u64) -> Run {
    let (mut writer, mut reader) = duplex(64 << 10);
    let stop = CancellationToken::new();
    let got = Arc::new(Mutex::new(Got::default()));
    let (session, owner, cancel) = (Arc::clone(session), owner.to_owned(), stop.clone());
    let stream = tokio::spawn(async move {
        session
            .attach(&mut writer, from, &owner, generation, &cancel)
            .await
    });
    let kept = Arc::clone(&got);
    let reader = tokio::spawn(async move {
        while let Ok(message) = read_frame(&mut reader).await {
            match message {
                Message::Record(record) => lock(&kept).records.push(record),
                Message::Detached(detached) => lock(&kept).detached = detached.reason,
                other => panic!("not a frame of an attach stream: {other:?}"),
            }
        }
    });
    Run {
        stop,
        got,
        stream,
        reader,
    }
}

pub(crate) fn attach(session: &Arc<Session>, from: u64) -> Run {
    attach_as(session, from, "", 0)
}

/// A whole stream, which must end with the exit.
pub(crate) async fn replay(session: &Arc<Session>, from: u64) -> Vec<Record> {
    let (records, detached, result) = attach(session, from).finish().await;
    result.expect("the attach ends well");
    assert_eq!(detached, "exited");
    records
}

pub(crate) fn assert_dense(records: &[Record], first: u64) {
    for (record, want) in records.iter().zip(first..) {
        assert_eq!(record.seq, want);
    }
}

pub(crate) fn is(record: &Record, kind: Kind) -> bool {
    record.kind == kind as u8
}

pub(crate) fn output(records: &[Record]) -> String {
    let bytes: Vec<u8> = records
        .iter()
        .filter(|record| is(record, Kind::Output))
        .flat_map(|record| record.payload.clone())
        .collect();
    String::from_utf8_lossy(&bytes).replace('\r', "")
}

type OnSync = Arc<dyn Fn() + Send + Sync>;

/// The real filesystem with a step before every sync of a file.
pub(crate) struct SlowSync(OnSync);

struct SlowFile {
    file: Box<dyn File>,
    before: OnSync,
}

impl std::io::Read for SlowFile {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(into)
    }
}

impl std::io::Write for SlowFile {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

impl File for SlowFile {
    fn sync(&mut self) -> std::io::Result<()> {
        (self.before)();
        self.file.sync()
    }

    fn truncate(&mut self, size: u64) -> std::io::Result<()> {
        self.file.truncate(size)
    }
}

impl Fs for SlowSync {
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        OsFs.create_dir_all(path)
    }

    fn open(&self, path: &Path, how: Open) -> std::io::Result<Box<dyn File>> {
        Ok(Box::new(SlowFile {
            file: OsFs.open(path, how)?,
            before: Arc::clone(&self.0),
        }))
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        OsFs.remove(path)
    }

    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        OsFs.rename(from, to)
    }

    fn read_dir(&self, path: &Path) -> std::io::Result<Vec<std::ffi::OsString>> {
        OsFs.read_dir(path)
    }

    fn file_len(&self, path: &Path) -> std::io::Result<u64> {
        OsFs.file_len(path)
    }

    fn sync_dir(&self, path: &Path) -> std::io::Result<()> {
        OsFs.sync_dir(path)
    }
}

impl SlowSync {
    /// Every sync takes `time` longer.
    pub(crate) fn stalled(time: Duration) -> Self {
        Self(Arc::new(move || std::thread::sleep(time)))
    }

    /// Every sync waits until the returned gate is opened.
    pub(crate) fn gated() -> (Self, Gate) {
        let gate = Gate(Arc::default());
        let held = Arc::clone(&gate.0);
        let wait = move || {
            let (open, changed) = &*held;
            drop(unpoisoned(changed.wait_while(lock(open), |open| !*open)));
        };
        (Self(Arc::new(wait)), gate)
    }
}

/// Opens on drop, so a failing test does not hang.
pub(crate) struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    pub(crate) fn open(&self) {
        *lock(&self.0.0) = true;
        self.0.1.notify_all();
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.open();
    }
}

pub(crate) fn session_dir(state: &Path, id: &str) -> PathBuf {
    state.join("journal").join(id)
}

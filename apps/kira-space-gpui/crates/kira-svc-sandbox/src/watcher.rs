//! Seatbelt reports refusals only to the unified log. One shared `log stream` child serves every
//! watched run and ends a while after the last one.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use backon::{BackoffBuilder as _, Retryable as _};
use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_process::lines::Lines;
use kira_process::run::{self, Group, Kill, Options, Sink, Stdin, own_env};
use regex::Regex;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::denials::{Denial, Hub};

const PREDICATE: &str = r#"sender == "Sandbox" AND eventMessage CONTAINS " deny(""#;
const GRACE: Duration = Duration::from_secs(30);
const WAITS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];
const MAX_LOG_LINE: usize = 1 << 20;

/// A constant pattern; `denial_lines_match_go` fails should it stop compiling.
static DENY_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^Sandbox: (.+)\(([0-9]+)\) deny\([0-9]+\) ([^\t\n\x0c\r ]+)(?: (.*))?$").ok()
});

/// One ndjson line of `log stream`: the process id and the refusal.
pub fn parse_denial(line: &[u8]) -> Option<(i32, Denial)> {
    let event: serde_json::Value = serde_json::from_slice(line).ok()?;
    let message = event.get("eventMessage")?.as_str()?;
    let found = DENY_LINE.as_ref()?.captures(message)?;
    let group = |index| found.get(index).map_or("", |group| group.as_str());
    let pid = group(2).parse().unwrap_or(0);
    Some((pid, Denial::new(group(3), group(4), group(1))))
}

/// The live processes, asked once for a batch of refusals.
pub trait Processes: Send + Sync {
    /// Each live process id with its parent's.
    fn parents(&self) -> HashMap<i32, i32>;
}

pub struct System;

impl Processes for System {
    fn parents(&self) -> HashMap<i32, i32> {
        kira_os::procs::list()
            .unwrap_or_default()
            .into_iter()
            .map(|entry| (entry.pid, entry.parent))
            .collect()
    }
}

/// The source of log lines.
pub trait LogStream: Send + Sync {
    /// Gives `on_bytes` the output until it ends or `cancel`.
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        on_bytes: &'a mut (dyn FnMut(&[u8]) + Send),
    ) -> BoxFuture<'a, io::Result<()>>;
}

/// `/usr/bin/log stream` of the refusals.
pub struct UnifiedLog;

impl LogStream for UnifiedLog {
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        on_bytes: &'a mut (dyn FnMut(&[u8]) + Send),
    ) -> BoxFuture<'a, io::Result<()>> {
        Box::pin(async move {
            let argv: Vec<OsString> = [
                "/usr/bin/log",
                "stream",
                "--style",
                "ndjson",
                "--level",
                "default",
                "--predicate",
                PREDICATE,
            ]
            .map(OsString::from)
            .to_vec();
            let options = Options {
                dir: None,
                env: own_env(),
                group: Group::Group,
                stdin: Stdin::Null,
                stdout: Sink::Each(on_bytes),
                stderr: Sink::Null,
                timeout: None,
                grace: Duration::from_secs(1),
                kill: Kill::Now,
                on_start: None,
            };
            run::run(cancel, &argv, options).await.map(drop)
        })
    }
}

#[derive(Default)]
struct State {
    /// Run to the process its sandbox started as.
    roots: HashMap<String, i32>,
    /// Run to the process names already attributed to it.
    names: HashMap<String, HashSet<String>>,
    running: bool,
}

pub struct Watcher {
    hub: Arc<Hub>,
    processes: Arc<dyn Processes>,
    log: Arc<dyn LogStream>,
    state: Mutex<State>,
    /// Changes with every watch and release.
    changed: watch::Sender<()>,
}

impl Watcher {
    pub fn new(hub: Arc<Hub>, processes: Arc<dyn Processes>, log: Arc<dyn LogStream>) -> Arc<Self> {
        Arc::new(Self {
            hub,
            processes,
            log,
            state: Mutex::default(),
            changed: watch::channel(()).0,
        })
    }

    /// Watches the process tree at `pid` for `run_id`. A returned future is the shared log
    /// reader that has to be driven: it is there when none runs yet, and ends after the grace
    /// without a watched run, on `stop`, or when the log stays unavailable.
    pub fn watch(
        self: &Arc<Self>,
        pid: i32,
        run_id: &str,
        stop: &CancellationToken,
    ) -> Option<impl Future<Output = ()> + Send + 'static + use<>> {
        let start = {
            let mut state = lock(&self.state);
            state.roots.insert(run_id.to_owned(), pid);
            !std::mem::replace(&mut state.running, true)
        };
        self.changed.send_replace(());
        start.then(|| Arc::clone(self).read(stop.clone()))
    }

    pub fn release(&self, run_id: &str) {
        {
            let mut state = lock(&self.state);
            state.roots.remove(run_id);
            state.names.remove(run_id);
        }
        self.changed.send_replace(());
    }

    async fn read(self: Arc<Self>, stop: CancellationToken) {
        // Dropping the reading side kills the child.
        tokio::select! {
            () = self.follow(&stop) => {}
            () = self.idle() => {}
        }
    }

    /// Returns once no run was watched for the grace, having marked the reader as gone.
    async fn idle(&self) {
        let mut changed = self.changed.subscribe();
        loop {
            changed.mark_unchanged();
            if lock(&self.state).roots.is_empty() {
                let waited = tokio::time::timeout(GRACE, changed.changed()).await;
                if waited.is_err() {
                    let mut state = lock(&self.state);
                    if state.roots.is_empty() {
                        state.running = false;
                        return;
                    }
                }
            } else if changed.changed().await.is_err() {
                return;
            }
        }
    }

    /// Reads the log, starting it again after each end. A stream that gave a line earns all its
    /// waits again.
    async fn follow(&self, cancel: &CancellationToken) {
        let mut waits = WAITS.to_vec();
        loop {
            // `Err(true)`: the stream gave lines before it ended.
            let this = self;
            let attempt = move || async move {
                let mut lines = Lines::new(MAX_LOG_LINE);
                let mut healthy = false;
                let mut on_bytes = |bytes: &[u8]| this.dispatch(&mut lines, bytes, &mut healthy);
                let ended = this.log.run(cancel, &mut on_bytes).await;
                if let Err(error) = ended {
                    tracing::debug!(scope = "agentsandbox", err = %error, "sandbox: log stream");
                }
                Err::<(), bool>(healthy)
            };
            let schedule = waits.clone().into_iter().build();
            let retrying = attempt
                .retry(schedule)
                .sleep(tokio::time::sleep)
                .when(|healthy: &bool| !*healthy && !cancel.is_cancelled());
            let ended = tokio::select! {
                () = cancel.cancelled() => return,
                ended = retrying => ended,
            };
            if cancel.is_cancelled() {
                return;
            }
            if ended != Err(true) {
                break;
            }
            tokio::select! {
                () = cancel.cancelled() => return,
                () = tokio::time::sleep(WAITS[0]) => {}
            }
            waits = WAITS[1..].to_vec();
        }
        tracing::warn!(
            scope = "agentsandbox",
            "sandbox: denial log unavailable; continuing without denials"
        );
        // The next watch starts a new reader.
        lock(&self.state).running = false;
    }

    fn dispatch(&self, lines: &mut Lines, bytes: &[u8], healthy: &mut bool) {
        let mut found = Vec::new();
        lines.write(bytes, |line, cut| {
            *healthy = true;
            if !cut && let Some(denial) = parse_denial(line) {
                found.push(denial);
            }
        });
        if found.is_empty() {
            return;
        }
        let parents = self.processes.parents();
        for (pid, denial) in found {
            match self.attribute(pid, &denial.process, &parents) {
                Some(run) => {
                    self.hub.emit(&run, denial);
                }
                None => tracing::debug!(
                    scope = "agentsandbox",
                    op = %denial.op,
                    process = %denial.process,
                    "sandbox: unattributed denial"
                ),
            }
        }
    }

    /// The run that owns `pid`, found by walking its parents up to a watched root. A process that
    /// is gone is taken by a name already seen, and only when one run could own it.
    fn attribute(&self, pid: i32, process: &str, parents: &HashMap<i32, i32>) -> Option<String> {
        let mut state = lock(&self.state);
        let roots: HashMap<i32, &String> =
            state.roots.iter().map(|(run, pid)| (*pid, run)).collect();
        let mut current = pid;
        let mut run = None;
        for _ in 0..64 {
            if let Some(owner) = roots.get(&current) {
                run = Some((*owner).clone());
                break;
            }
            let Some(parent) = parents.get(&current).copied() else {
                if current == pid && roots.len() == 1 {
                    run = roots
                        .values()
                        .next()
                        .filter(|run| {
                            state
                                .names
                                .get(**run)
                                .is_some_and(|names| names.contains(process))
                        })
                        .map(|run| (*run).clone());
                }
                break;
            };
            if parent <= 1 {
                break;
            }
            current = parent;
        }
        drop(roots);
        if let Some(run) = &run {
            state
                .names
                .entry(run.clone())
                .or_default()
                .insert(process.to_owned());
        }
        run
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use kira_base::clock::SystemClock;

    use super::*;

    const DENY: &[u8] =
        b"{\"eventMessage\":\"Sandbox: cat(42) deny(1) file-read-data /Users/x/secret\"}\n";

    struct NoProcesses;

    impl Processes for NoProcesses {
        fn parents(&self) -> HashMap<i32, i32> {
            HashMap::new()
        }
    }

    /// Ends at once; with `healthy` every other run gives a line first.
    #[derive(Default)]
    struct Ending {
        healthy: bool,
        starts: AtomicUsize,
    }

    impl LogStream for Ending {
        fn run<'a>(
            &'a self,
            _: &'a CancellationToken,
            on_bytes: &'a mut (dyn FnMut(&[u8]) + Send),
        ) -> BoxFuture<'a, io::Result<()>> {
            let start = self.starts.fetch_add(1, Ordering::SeqCst);
            if self.healthy && start.is_multiple_of(2) {
                on_bytes(DENY);
            }
            Box::pin(async { Ok(()) })
        }
    }

    fn watcher(log: Arc<Ending>) -> Arc<Watcher> {
        let hub = Arc::new(Hub::new(Arc::new(SystemClock)));
        Watcher::new(hub, Arc::new(NoProcesses), log)
    }

    #[test]
    fn attribute_vanished_process() {
        let watcher = watcher(Arc::default());
        lock(&watcher.state).roots.insert("run-1".to_owned(), 10);
        let none = HashMap::new();
        assert_eq!(watcher.attribute(42, "cat", &none), None);
        lock(&watcher.state)
            .names
            .entry("run-1".to_owned())
            .or_default()
            .insert("cat".to_owned());
        assert_eq!(
            watcher.attribute(42, "cat", &none),
            Some("run-1".to_owned())
        );
        assert_eq!(watcher.attribute(43, "Safari", &none), None);
    }

    #[tokio::test(start_paused = true)]
    async fn loop_restarts_after_give_up() {
        let log = Arc::new(Ending::default());
        let watcher = watcher(Arc::clone(&log));
        let stop = CancellationToken::new();
        let reader = watcher.watch(1, "run-1", &stop).expect("a reader");
        assert!(watcher.watch(2, "run-2", &stop).is_none());
        reader.await;
        assert_eq!(log.starts.load(Ordering::SeqCst), WAITS.len() + 1);
        let again = watcher.watch(2, "run-2", &stop).expect("a new reader");
        again.await;
        assert_eq!(log.starts.load(Ordering::SeqCst), 2 * (WAITS.len() + 1));
    }

    #[tokio::test(start_paused = true)]
    async fn loop_resets_failures_after_healthy_stream() {
        let log = Arc::new(Ending {
            healthy: true,
            ..Ending::default()
        });
        let watcher = watcher(Arc::clone(&log));
        let stop = CancellationToken::new();
        let reader = watcher.watch(1, "run-1", &stop).expect("a reader");
        let reader = tokio::spawn(reader);
        while log.starts.load(Ordering::SeqCst) < 4 * (WAITS.len() + 1) {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        assert!(!reader.is_finished());
        stop.cancel();
        reader.await.expect("reader");
    }
}

//! The lines of one run: masked, cut and queued as they come, then stored in batches and pushed
//! once stored. A push never says more than the store holds.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::mask::Masker;
use kira_base::sync::lock;
use kira_base::text::cut_to;
use kira_process::text::sanitize_line;
use kira_svc_agents::headless::{STREAM_STDERR, STREAM_STDOUT};
use kira_wire::scriptruns::{LogChunk, LogPush};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::seams::{KEEP_LOG_LINES, RunStore, Told};

const FLUSH_EVERY: Duration = Duration::from_millis(250);
const MAX_LINE_BYTES: usize = 2 << 10;
const TAIL_LINES: usize = 40;

pub(crate) const HIDDEN_OUTPUT: &str = "output hidden: secret mask unreadable";
const LOST_OUTPUT: &str = "earlier output was dropped by the runner while the app was closed";

#[derive(Default)]
struct State {
    seq: i64,
    /// Lines the store does not have yet, at most as many as it keeps.
    pending: VecDeque<LogChunk>,
    tail: VecDeque<String>,
    last_stderr: String,
    noticed: bool,
}

/// The log of one run. [`LogSink::add`] never waits; [`LogSink::pump`] does the storing.
pub struct LogSink {
    run_id: String,
    store: Arc<dyn RunStore>,
    told: Arc<dyn Told>,
    masker: Masker,
    /// The run's mask could not be rebuilt: one notice instead of output.
    hidden: bool,
    state: Mutex<State>,
    wake: Notify,
    closed: CancellationToken,
}

impl LogSink {
    pub fn new(
        store: Arc<dyn RunStore>,
        told: Arc<dyn Told>,
        run_id: &str,
        masker: Masker,
    ) -> Self {
        Self {
            run_id: run_id.to_owned(),
            store,
            told,
            masker,
            hidden: false,
            state: Mutex::default(),
            wake: Notify::new(),
            closed: CancellationToken::new(),
        }
    }

    /// Continues the stored log of a run an earlier process followed, its numbers going on after
    /// the last stored one. Without a `masker` no output line is kept.
    pub fn resume(
        store: Arc<dyn RunStore>,
        told: Arc<dyn Told>,
        run_id: &str,
        masker: Option<Masker>,
    ) -> Self {
        let last = store.last_log_seq(run_id).unwrap_or_else(|error| {
            tracing::warn!(scope = "scriptruns", run = run_id, %error, "last log seq");
            0
        });
        let hidden = masker.is_none();
        let sink = Self::new(store, told, run_id, masker.unwrap_or_default());
        lock(&sink.state).seq = last;
        Self { hidden, ..sink }
    }

    /// Queues one line of `stream`.
    pub fn add(&self, stream: &str, text: &str) {
        let (stream, text) = if self.hidden {
            let mut state = lock(&self.state);
            if std::mem::replace(&mut state.noticed, true) {
                return;
            }
            (STREAM_STDOUT, HIDDEN_OUTPUT)
        } else {
            (stream, text)
        };
        // Mask before the cut: a cut value would pass.
        let masked = self.masker.mask(text);
        let text = cut_to(&masked, MAX_LINE_BYTES, "…").into_owned();

        let mut state = lock(&self.state);
        state.tail.push_back(text.clone());
        if state.tail.len() > TAIL_LINES {
            state.tail.pop_front();
        }
        if stream == STREAM_STDERR && !text.trim().is_empty() {
            text.clone_into(&mut state.last_stderr);
        }
        state.seq += 1;
        let chunk = LogChunk {
            seq: state.seq,
            stream: stream.to_owned(),
            text,
        };
        state.pending.push_back(chunk);
        if state.pending.len() > KEEP_LOG_LINES {
            state.pending.pop_front();
        }
        if state.pending.len() == 1 {
            self.wake.notify_one();
        }
    }

    /// Notes that the runner dropped output while the app was closed.
    pub fn gap(&self) {
        self.add(STREAM_STDOUT, LOST_OUTPUT);
    }

    /// Lines the store does not have yet.
    pub fn queued(&self) -> usize {
        lock(&self.state).pending.len()
    }

    /// Ends the log: the pump stores what is queued and returns.
    pub fn close(&self) {
        self.closed.cancel();
        self.wake.notify_one();
    }

    pub fn last_stderr(&self) -> String {
        lock(&self.state).last_stderr.clone()
    }

    /// The last lines that hold text, without escape sequences.
    pub fn output_tail(&self) -> String {
        let state = lock(&self.state);
        let lines: Vec<String> = state
            .tail
            .iter()
            .map(|line| sanitize_line(line.as_bytes()).trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
        lines.join("\n")
    }

    /// Stores what is queued every 250 ms until the log is closed and empty. One task runs it, so
    /// batches keep their order.
    pub async fn pump(&self) {
        loop {
            if self.queued() == 0 {
                if self.closed.is_cancelled() {
                    return;
                }
                self.wake.notified().await;
                continue;
            }
            tokio::select! {
                () = tokio::time::sleep(FLUSH_EVERY) => {}
                () = self.closed.cancelled() => {}
            }
            self.flush();
        }
    }

    /// Runs `child`, which fills the log, while the pump stores it; the log closes with the child.
    pub async fn around<T>(&self, child: impl Future<Output = T>) -> T {
        let child = async {
            let ended = child.await;
            self.close();
            ended
        };
        let (ended, ()) = tokio::join!(child, self.pump());
        ended
    }

    fn flush(&self) {
        let chunks: Vec<LogChunk> = std::mem::take(&mut lock(&self.state).pending).into();
        if chunks.is_empty() {
            return;
        }
        if let Err(error) = self.store.append_logs(&self.run_id, &chunks) {
            tracing::warn!(scope = "scriptruns", run = %self.run_id, %error, "append log");
            return;
        }
        self.told.log(LogPush {
            run_id: self.run_id.clone(),
            chunks,
        });
    }
}

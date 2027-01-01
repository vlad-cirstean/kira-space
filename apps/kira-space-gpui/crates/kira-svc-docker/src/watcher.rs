//! The engine's event stream, open while a window watches, told to every window as changed kinds.

use std::collections::HashSet;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http_body_util::BodyExt as _;
use kira_base::sync::lock;
use kira_process::lines::{Lines, MAX_LINE};
use kira_service::Ctx;
use kira_wire::channels::{DOCKER_CHANGED, DOCKER_STATUS};
use kira_wire::docker::ChangedEvent;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;
use tokio::time::{Sleep, sleep};
use tokio_util::sync::CancellationToken;

use crate::engine::{Engine, EngineError};
use crate::events::{KINDS, Pending, WINDOW, change_of};

const RETRY_WAIT: Duration = Duration::from_secs(2);

/// Told of a change that restore tracks.
pub type Kick = Box<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct State {
    windows: HashSet<String>,
    /// Ends the whole loop.
    stop: Option<CancellationToken>,
    /// Ends the current stream, so that the loop connects again.
    stream: Option<CancellationToken>,
}

pub struct Watcher {
    ctx: Ctx,
    engine: Arc<Engine>,
    kick: Kick,
    state: Mutex<State>,
}

enum Ended {
    /// Kicked or stopped.
    Cancelled,
    Failed,
}

impl Watcher {
    pub fn new(ctx: Ctx, engine: Arc<Engine>, kick: Kick) -> Arc<Self> {
        Arc::new(Self {
            ctx,
            engine,
            kick,
            state: Mutex::default(),
        })
    }

    pub fn watch(self: &Arc<Self>, window: &str) {
        let mut state = lock(&self.state);
        state.windows.insert(window.to_owned());
        if state.stop.is_some() {
            return;
        }
        let (ctx, stop) = self.ctx.cancellable();
        state.stop = Some(stop.clone());
        let this = self.clone();
        ctx.spawn("docker events", async move {
            this.run(stop).await;
            Ok(())
        });
    }

    pub fn unwatch(&self, window: &str) {
        let mut state = lock(&self.state);
        state.windows.remove(window);
        if state.windows.is_empty() {
            stop(&mut state);
        }
    }

    pub fn watching(&self) -> bool {
        !lock(&self.state).windows.is_empty()
    }

    /// Connects again, to whatever engine is now chosen.
    pub fn restart(&self) {
        if let Some(stream) = &lock(&self.state).stream {
            stream.cancel();
        }
    }

    pub fn end_all(&self) {
        let mut state = lock(&self.state);
        state.windows.clear();
        stop(&mut state);
    }

    fn changed(&self, kinds: Vec<String>) {
        self.ctx
            .events()
            .emit(DOCKER_CHANGED, ChangedEvent { kinds });
    }

    async fn send_status(&self) -> bool {
        let status = self.engine.status(false).await;
        let up = status.state == "ok";
        self.ctx.events().emit(DOCKER_STATUS, status);
        up
    }

    async fn run(&self, stop: CancellationToken) {
        let mut failed = false;
        let work = async {
            loop {
                if failed {
                    if !self.send_status().await {
                        sleep(RETRY_WAIT).await;
                        continue;
                    }
                    (self.kick)();
                    self.changed(KINDS.map(str::to_owned).into());
                    failed = false;
                }
                let stream = stop.child_token();
                lock(&self.state).stream = Some(stream.clone());
                if matches!(self.stream(&stream).await, Ended::Failed) {
                    failed = true;
                    self.send_status().await;
                    sleep(RETRY_WAIT).await;
                }
            }
        };
        tokio::select! {
            () = stop.cancelled() => {}
            () = work => {}
        }
    }

    /// Forwards the changes of one engine stream until it ends.
    async fn stream(&self, kicked: &CancellationToken) -> Ended {
        let mut pending = Pending::default();
        let ended = tokio::select! {
            () = kicked.cancelled() => Ended::Cancelled,
            // Every way out of the stream but a kick is a failure.
            _failed = self.forward(&mut pending) => Ended::Failed,
        };
        if let Some(kinds) = pending.take() {
            self.changed(kinds);
        }
        ended
    }

    async fn forward(&self, pending: &mut Pending) -> Result<(), EngineError> {
        let client = self.engine.client().await?;
        let filters = serde_json::json!({ "type": KINDS }).to_string();
        let filters = utf8_percent_encode(&filters, NON_ALPHANUMERIC);
        let mut body = client.stream(&format!("/events?filters={filters}")).await?;
        let mut due: Option<Pin<Box<Sleep>>> = None;
        let mut lines = Lines::new(MAX_LINE);
        loop {
            tokio::select! {
                frame = body.frame() => {
                    let Some(frame) = frame else {
                        return Ok(());
                    };
                    let Ok(data) = frame.map_err(EngineError::transport)?.into_data() else {
                        continue;
                    };
                    lines.write(&data, |line, _| self.take_in(line, pending, &mut due));
                }
                () = async { if let Some(due) = &mut due { due.await } }, if due.is_some() => {
                    due = None;
                    if let Some(kinds) = pending.take() {
                        self.changed(kinds);
                    }
                }
            }
        }
    }

    /// One event line. The first change of a burst starts the window.
    fn take_in(&self, line: &[u8], pending: &mut Pending, due: &mut Option<Pin<Box<Sleep>>>) {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let Some(change) = change_of(&event) else {
            return;
        };
        if change.kicks_restore {
            (self.kick)();
        }
        if pending.add(change.kind) {
            *due = Some(Box::pin(sleep(WINDOW)));
        }
    }
}

fn stop(state: &mut State) {
    if let Some(stop) = state.stop.take() {
        stop.cancel();
    }
    state.stream = None;
}

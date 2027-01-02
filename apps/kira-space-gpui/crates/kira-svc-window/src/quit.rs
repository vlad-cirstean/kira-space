//! Quit: ask first when live work or unsaved files would be lost, then flush every window.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use kira_messages::text::backend::PromptQuitTitle;
use kira_service::{Ctx, QuitAnswer, ServiceError, codes};
use kira_svc_prompts::Opened;
use kira_wire::channels::APP_FLUSH_BEFORE_CLOSE;
use kira_wire::prompts::Kind;
use kira_wire::shell::QuitStatus;
use tokio::sync::Notify;
use tokio::time::timeout;

use crate::closing::FLUSH_LIMIT;
use crate::service::WindowService;
use crate::work::{Work, WorkKind};

/// The longest one source of live work may take to answer.
const WORK_LIMIT: Duration = Duration::from_secs(10);
const PROMPT_REF: &str = "app";
const APP: &str = "Space";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Asking,
    /// "Stop all" when `stop_work`.
    Confirmed {
        stop_work: bool,
    },
    Flushing,
}

#[derive(Default)]
pub(crate) struct Quit {
    phase: Phase,
    /// The windows that still owe the quit flush.
    owing: HashSet<String>,
    flushed: Arc<Notify>,
}

impl Quit {
    /// A quit is under way, so window closes stop asking.
    pub(crate) fn quitting(&self) -> bool {
        matches!(self.phase, Phase::Confirmed { .. } | Phase::Flushing)
    }

    /// One window's ack of the quit flush.
    pub(crate) fn ack(&mut self, key: &str) {
        if self.owing.remove(key) && self.owing.is_empty() {
            self.flushed.notify_one();
        }
    }
}

impl WindowService {
    async fn live_work(&self) -> Vec<Work> {
        let mut work = Vec::new();
        for source in &self.work {
            match timeout(WORK_LIMIT, source.live()).await {
                Ok(found) => work.extend(found),
                Err(_) => {
                    tracing::warn!(scope = "lifecycle", "a source of live work did not answer")
                }
            }
        }
        work
    }

    pub(crate) async fn quit_status(&self) -> QuitStatus {
        let work = self.live_work().await;
        let count = |kind| {
            i64::try_from(work.iter().filter(|w| w.kind == kind).count()).unwrap_or(i64::MAX)
        };
        let keepable =
            i64::try_from(work.iter().filter(|w| w.keepable).count()).unwrap_or(i64::MAX);
        let state = self.state();
        QuitStatus {
            asking: state.quit.phase == Phase::Asking,
            agents: count(WorkKind::Agent),
            runs: count(WorkKind::Run),
            scripts: count(WorkKind::Script),
            other: count(WorkKind::Other),
            keepable,
            unsaved: state.closing.unsaved_files(),
        }
    }

    pub(crate) fn confirm_quit(&self, ctx: &Ctx, work: &str) -> Result<(), ServiceError> {
        if work != "stop" && work != "keep" {
            return Err(ServiceError::new(
                codes::CONTRACT,
                r#"work must be "stop" or "keep""#,
            ));
        }
        {
            let mut state = self.state();
            if state.quit.phase != Phase::Asking {
                return Ok(());
            }
            state.quit.phase = Phase::Confirmed {
                stop_work: work == "stop",
            };
        }
        self.withdraw_prompt();
        ctx.quit();
        Ok(())
    }

    pub(crate) fn cancel_quit(&self) {
        {
            let mut state = self.state();
            if state.quit.phase != Phase::Asking {
                return;
            }
            state.quit.phase = Phase::Idle;
        }
        self.withdraw_prompt();
    }

    fn withdraw_prompt(&self) {
        if let Some(router) = self.router() {
            router.close(&Kind::QUIT, PROMPT_REF);
        }
    }

    pub(crate) async fn run_quit(&self) -> QuitAnswer {
        let phase = self.state().quit.phase;
        match phase {
            Phase::Flushing => return QuitAnswer::Held,
            Phase::Confirmed { stop_work } => return self.flush(stop_work).await,
            Phase::Idle | Phase::Asking => {}
        }
        let status = self.quit_status().await;
        let live = status.agents + status.runs + status.scripts + status.other;
        if live == 0 && status.unsaved == 0 {
            let asked = self.state().quit.phase == Phase::Asking;
            if asked {
                self.withdraw_prompt();
            }
            return self.flush(false).await;
        }
        {
            let mut state = self.state();
            if state.quit.phase == Phase::Flushing {
                return QuitAnswer::Held;
            }
            state.quit.phase = Phase::Asking;
        }
        if let Some(router) = self.router() {
            router.open(Opened {
                kind: Kind::QUIT,
                reference: PROMPT_REF.to_owned(),
                origin: String::new(),
                title: PromptQuitTitle { app: &APP }.to_string(),
                created_at: None,
            });
            // A quit asked again shows the popup again: the user may have closed it.
            router.reveal(&Kind::QUIT).await;
        }
        QuitAnswer::Held
    }

    /// Bounds written, every window flushed or [`FLUSH_LIMIT`] over.
    async fn flush(&self, stop_work: bool) -> QuitAnswer {
        {
            let mut state = self.state();
            if state.quit.phase == Phase::Flushing {
                return QuitAnswer::Held;
            }
            state.quit.phase = Phase::Flushing;
        }
        self.finish_bounds().await;
        if stop_work {
            for source in &self.work {
                if timeout(WORK_LIMIT, source.stop_all()).await.is_err() {
                    tracing::warn!(scope = "lifecycle", "stopping live work timed out");
                }
            }
        }
        let flushed = {
            let mut state = self.state();
            let owing: HashSet<String> = state.registry.keys().into_iter().collect();
            let none = owing.is_empty();
            state.quit.owing = owing;
            (!none).then(|| state.quit.flushed.clone())
        };
        if let Some(ctx) = self.ctx() {
            ctx.events().emit(APP_FLUSH_BEFORE_CLOSE, ());
        }
        if let Some(flushed) = flushed
            && timeout(FLUSH_LIMIT, flushed.notified()).await.is_err()
        {
            tracing::warn!(scope = "lifecycle", "quit flush timed out");
        }
        QuitAnswer::Proceed
    }

    /// Stops the bounds writers and writes what they held.
    pub(crate) async fn finish_bounds(&self) {
        let Some(ctx) = self.ctx() else {
            return;
        };
        let writers: Vec<_> = self.state().bounds.drain().collect();
        for (key, writer) in writers {
            writer.finish(ctx, &self.db, &key).await;
        }
    }
}

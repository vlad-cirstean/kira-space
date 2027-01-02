//! A window's close: held for unsaved files, else one flush of at most [`FLUSH_LIMIT`].

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use kira_service::BoxFuture;
use kira_wire::channels::{WINDOW_CLOSE_HELD, WINDOW_FLUSH_BEFORE_CLOSE};
use kira_wire::hostcall::{CloseAction, CloseAnswer};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::registry::close_decision;
use crate::service::WindowService;

/// The longest one window's flush holds its close.
pub(crate) const FLUSH_LIMIT: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Closing {
    /// Files with unsaved edits by window.
    unsaved: HashMap<String, i64>,
    /// Closes the user confirmed, which ask nothing.
    released: HashSet<String>,
    /// Windows that flushed: their next close passes.
    passed: HashSet<String>,
    /// The running flush of a window: its ack, and who waits for the answer.
    running: HashMap<String, Run>,
}

struct Run {
    ack: Option<oneshot::Sender<()>>,
    waiting: Vec<oneshot::Sender<CloseAction>>,
}

impl Closing {
    pub(crate) fn set_unsaved(&mut self, key: String, count: i64) {
        if count <= 0 {
            self.unsaved.remove(&key);
        } else {
            self.unsaved.insert(key, count);
        }
    }

    pub(crate) fn unsaved_files(&self) -> i64 {
        self.unsaved.values().sum()
    }

    pub(crate) fn release(&mut self, key: &str) {
        self.released.insert(key.to_owned());
    }

    fn held(&self, key: &str) -> bool {
        self.unsaved.get(key).is_some_and(|n| *n > 0) && !self.released.contains(key)
    }

    /// The page's ack of the flush before a close.
    pub(crate) fn flushed(&mut self, key: &str) {
        if let Some(ack) = self.running.get_mut(key).and_then(|run| run.ack.take()) {
            ack.send(()).ok();
        }
    }

    /// What is remembered about a window that closed or hid.
    pub(crate) fn forget(&mut self, key: &str) {
        self.unsaved.remove(key);
        self.released.remove(key);
        self.passed.remove(key);
    }
}

fn answer(action: CloseAction) -> BoxFuture<'static, CloseAnswer> {
    Box::pin(async { CloseAnswer { action } })
}

fn wait(answered: oneshot::Receiver<CloseAction>) -> BoxFuture<'static, CloseAnswer> {
    Box::pin(async {
        CloseAnswer {
            action: answered.await.unwrap_or(CloseAction::CLOSE),
        }
    })
}

impl WindowService {
    /// One close request, decided at once so that a second one finds the first.
    pub(crate) fn close_window(&self, key: String) -> BoxFuture<'static, CloseAnswer> {
        let (Some(ctx), Some(service)) = (self.ctx(), self.me.upgrade()) else {
            return answer(CloseAction::CLOSE);
        };
        let mut state = self.state();
        let quitting = state.quit.quitting();
        let held = !quitting && state.closing.held(&key);
        let Some(ephemeral) = state.registry.get(&key).map(|e| e.ephemeral) else {
            drop(state);
            if held {
                ctx.events().emit_to(&key, WINDOW_CLOSE_HELD, ());
            }
            // A window this backend never opened still keeps its edits; the answer follows every
            // row write asked before it.
            let wrote = self.lane.sync();
            return Box::pin(async move {
                wrote.await;
                CloseAnswer {
                    action: if held {
                        CloseAction::HELD
                    } else {
                        CloseAction::CLOSE
                    },
                }
            });
        };
        let (reply, answered) = oneshot::channel();
        if let Some(run) = state.closing.running.get_mut(&key) {
            run.waiting.push(reply);
            return wait(answered);
        }
        if state.closing.passed.contains(&key) {
            return answer(CloseAction::CLOSE);
        }
        if held {
            drop(state);
            ctx.events().emit_to(&key, WINDOW_CLOSE_HELD, ());
            return answer(CloseAction::HELD);
        }
        let last = close_decision(ephemeral, state.registry.others_real(&key)).0;
        let (ack, acked) = oneshot::channel();
        state.closing.passed.insert(key.clone());
        state.closing.running.insert(
            key.clone(),
            Run {
                ack: Some(ack),
                waiting: vec![reply],
            },
        );
        drop(state);
        ctx.events().emit_to(&key, WINDOW_FLUSH_BEFORE_CLOSE, ());
        ctx.spawn("window close flush", async move {
            // Timed out, or the sender went with the backend: the close goes on.
            let _flushed = timeout(FLUSH_LIMIT, acked).await;
            let mut state = service.state();
            let action = if last {
                // A hidden window is asked again when it closes again.
                state.closing.forget(&key);
                CloseAction::HIDE
            } else {
                CloseAction::CLOSE
            };
            for reply in state
                .closing
                .running
                .remove(&key)
                .map(|run| run.waiting)
                .unwrap_or_default()
            {
                reply.send(action.clone()).ok();
            }
            Ok(())
        });
        wait(answered)
    }
}

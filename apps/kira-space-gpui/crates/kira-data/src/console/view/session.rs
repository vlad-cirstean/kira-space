//! What a console tab leaves on its session: the open transaction closing it must end, and the run
//! still out when it closes.

use std::collections::HashMap;

use gpui::{App, BorrowAppContext as _, Context, Global, Subscription};
use kira_core::tabs::Redraw;
use kira_studio::engine::EngineError;
use kira_studio::sql::{SessionEnd, Target, Transactions};
use kira_studio::view_op::new_op_id;

use super::ConsoleView;
use crate::console::{Executed, execute, outcome};

/// A run whose reply is still out. It outlives the view, which a closing tab drops, and a Stop,
/// which only ends the wait: the reply still says what the run left open.
struct Running {
    tab_id: String,
    kind: String,
    target: Target,
    statements: Vec<String>,
    stopped: bool,
    closed: bool,
}

#[derive(Default)]
struct Sessions {
    transactions: Transactions,
    /// By operation id.
    running: HashMap<String, Running>,
}

impl Global for Sessions {}

fn update<T>(cx: &mut App, f: impl FnOnce(&mut Sessions) -> T) -> T {
    cx.default_global::<Sessions>();
    cx.update_global::<Sessions, _>(|sessions, _| f(sessions))
}

pub(super) fn has_open(tab_id: &str, cx: &App) -> bool {
    cx.try_global::<Sessions>()
        .is_some_and(|s| s.transactions.has_open(tab_id))
}

pub(super) fn watch(redraw: Redraw, cx: &mut App) -> Subscription {
    cx.observe_global::<Sessions>(move |cx| redraw(cx))
}

fn end(end: SessionEnd, tab_id: &str, cx: &mut App) {
    let target = end.target;
    let reply = execute(
        &new_op_id(),
        tab_id,
        &target.connection_id,
        &target.path,
        &end.statements,
        cx,
    );
    // The tab is gone, so no view is left to show a failure.
    cx.spawn(async move |_| drop(reply.await)).detach();
}

/// The tab closed: cancels its runs, and ends the transaction it leaves open.
pub(super) fn closed(tab_id: &str, cx: &mut App) {
    let (cancel, open) = update(cx, |all| {
        let mut pending = false;
        let mut cancel = Vec::new();
        for (op_id, run) in all.running.iter_mut().filter(|(_, r)| r.tab_id == tab_id) {
            pending = true;
            run.closed = true;
            if !run.stopped {
                cancel.push(op_id.clone());
            }
        }
        // A run still out ends the session itself, once its reply tells what it opened.
        let open = (!pending).then(|| all.transactions.take(tab_id)).flatten();
        (cancel, open)
    });
    for op_id in cancel {
        kira_studio::data::cancel(&op_id, cx);
    }
    if let Some(open) = open {
        end(open, tab_id, cx);
    }
}

/// Records what a run's reply says, whether or not anyone still waits for it.
fn settle(op_id: &str, reply: &Result<Executed, EngineError>, cx: &mut App) {
    let ended = update(cx, |all| {
        let run = all.running.remove(op_id)?;
        all.transactions.track(
            &run.tab_id,
            &run.kind,
            run.target,
            &run.statements,
            outcome(reply),
        );
        let last = run.closed && !all.running.values().any(|r| r.tab_id == run.tab_id);
        let open = last.then(|| all.transactions.take(&run.tab_id)).flatten()?;
        Some((open, run.tab_id))
    });
    if let Some((open, tab_id)) = ended {
        end(open, &tab_id, cx);
    }
}

impl ConsoleView {
    fn target(&self) -> Target {
        Target {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
        }
    }

    pub(super) fn send(&mut self, op_id: String, statements: Vec<String>, cx: &mut Context<Self>) {
        let reply = execute(
            &op_id,
            &self.tab_id,
            &self.connection_id,
            &self.path,
            &statements,
            cx,
        );
        let run = Running {
            tab_id: self.tab_id.clone(),
            kind: self.kind.clone(),
            target: self.target(),
            statements,
            stopped: false,
            closed: false,
        };
        update(cx, |all| all.running.insert(op_id.clone(), run));
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            cx.update(|cx| settle(&op_id, &reply, cx));
            // No view is left after the tab closed.
            this.update(cx, |view, cx| view.landed(&op_id, reply, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn landed(
        &mut self,
        op_id: &str,
        reply: Result<Executed, EngineError>,
        cx: &mut Context<Self>,
    ) {
        // Stopped or superseded.
        if !self.run.awaits(op_id) {
            return;
        }
        self.run.landed(op_id, reply, self.new_result_set);
        self.show_active(cx);
    }

    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(op_id) = self.run.stop() {
            update(cx, |all| {
                if let Some(run) = all.running.get_mut(&op_id) {
                    run.stopped = true;
                }
            });
            kira_studio::data::cancel(&op_id, cx);
            if let Some(explain_op) = self.explain_op.take() {
                kira_studio::data::cancel(&explain_op, cx);
            }
            self.checking = None;
        }
        cx.notify();
    }

    /// A lost connection took its sessions, and what they had open, with it.
    pub(super) fn forget_lost(&mut self, cx: &mut Context<Self>) {
        if !self.connected(cx) && has_open(&self.tab_id, cx) {
            let id = self.connection_id.clone();
            update(cx, |all| all.transactions.forget_connection(&id));
        }
    }
}

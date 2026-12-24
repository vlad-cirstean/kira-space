//! What a console tab leaves on its session: the open transaction closing it must end, and the run
//! still out when it closes.

use std::collections::HashMap;

use gpui::{App, BorrowAppContext as _, Context, Global, Subscription};
use kira_core::tabs::Redraw;
use kira_studio::engine::EngineError;
use kira_studio::sql::{Failure, RunOutcome, SessionEnd, Target, Transactions};
use kira_studio::view_op::new_op_id;

use super::ConsoleView;
use crate::console::{Executed, execute, outcome};

/// A run waited for. It outlives the view, which a closing tab drops.
struct Running {
    op_id: String,
    kind: String,
    target: Target,
    statements: Vec<String>,
    closed: bool,
}

#[derive(Default)]
struct Sessions {
    transactions: Transactions,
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

/// The tab closed: cancels its run, and ends the transaction it leaves open.
pub(super) fn closed(tab_id: &str, cx: &mut App) {
    let (cancel, open) = update(cx, |all| {
        let cancel = all.running.get_mut(tab_id).map(|run| {
            run.closed = true;
            run.op_id.clone()
        });
        // A run still out ends the session itself, once its reply tells what it opened.
        let open = cancel
            .is_none()
            .then(|| all.transactions.take(tab_id))
            .flatten();
        (cancel, open)
    });
    if let Some(op_id) = cancel {
        kira_studio::data::cancel(&op_id, cx);
    }
    if let Some(open) = open {
        end(open, tab_id, cx);
    }
}

/// The reply of a run whose view is gone, or that a Stop no longer waits for.
fn unheard(tab_id: &str, op_id: &str, reply: &Result<Executed, EngineError>, cx: &mut App) {
    let open = update(cx, |all| {
        let run = all.running.get(tab_id)?;
        if run.op_id != op_id || !run.closed {
            return None;
        }
        let run = all.running.remove(tab_id)?;
        all.transactions.track(
            tab_id,
            &run.kind,
            run.target,
            &run.statements,
            outcome(reply),
        );
        all.transactions.take(tab_id)
    });
    if let Some(open) = open {
        end(open, tab_id, cx);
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
        let tab_id = self.tab_id.clone();
        let run = Running {
            op_id: op_id.clone(),
            kind: self.kind.clone(),
            target: self.target(),
            statements: statements.clone(),
            closed: false,
        };
        update(cx, |all| all.running.insert(tab_id.clone(), run));
        cx.spawn(async move |this, cx| {
            let reply = reply.await;
            // The reply goes to the view, which takes it, unless no view is left.
            let mut reply = Some(reply);
            this.update(cx, |view, cx| {
                if let Some(reply) = reply.take() {
                    view.landed(&op_id, &statements, reply, cx);
                }
            })
            .ok();
            if let Some(reply) = reply {
                cx.update(|cx| unheard(&tab_id, &op_id, &reply, cx));
            }
        })
        .detach();
        cx.notify();
    }

    fn landed(
        &mut self,
        op_id: &str,
        statements: &[String],
        reply: Result<Executed, EngineError>,
        cx: &mut Context<Self>,
    ) {
        let tab_id = self.tab_id.clone();
        let closed = cx.try_global::<Sessions>().is_some_and(|all| {
            let run = all.running.get(&tab_id);
            run.is_some_and(|run| run.op_id == op_id && run.closed)
        });
        if closed {
            return unheard(&tab_id, op_id, &reply, cx);
        }
        // Stopped or superseded.
        if !self.run.awaits(op_id) {
            return;
        }
        update(cx, |all| all.running.remove(&tab_id));
        self.track(statements, outcome(&reply), cx);
        self.run.landed(op_id, reply, self.new_result_set);
        self.show_active(cx);
    }

    fn track(&mut self, statements: &[String], outcome: RunOutcome, cx: &mut Context<Self>) {
        let (tab_id, kind, target) = (self.tab_id.clone(), self.kind.clone(), self.target());
        update(cx, |all| {
            all.transactions
                .track(&tab_id, &kind, target, statements, outcome);
        });
    }

    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        if let Some(op_id) = self.run.stop() {
            let tab_id = self.tab_id.clone();
            update(cx, |all| all.running.remove(&tab_id));
            // The engine may have applied statements before the cancel reached it.
            self.track(
                &[],
                RunOutcome {
                    failed: Some(Failure::default()),
                    open: None,
                },
                cx,
            );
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

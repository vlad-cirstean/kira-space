//! One backend write a view runs: pending flag and error text. The task lives in the action, so it
//! dies with its owner.

use std::future::Future;

use gpui::{App, Context, Task, Window};
use kira_backend::{BackendGone, CallError};
use kira_query::error::error_text;

use crate::log;

/// Pending and error of one write. An owner field, never a clone.
#[derive(Default)]
pub struct AsyncAction {
    task: Option<Task<()>>,
    pending: bool,
    error: Option<String>,
    cause: Option<CallError>,
}

impl AsyncAction {
    pub fn pending(&self) -> bool {
        self.pending
    }

    /// The failure as a view shows it.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The failure, for a branch on its code.
    pub fn cause(&self) -> Option<&CallError> {
        self.cause.as_ref()
    }

    pub fn reset(&mut self) {
        self.error = None;
        self.cause = None;
    }

    /// Records a failure that did not come from a run.
    pub fn fail(&mut self, error: CallError) {
        self.error = Some(error_text(&error));
        self.cause = Some(error);
    }

    /// Runs `work` unless one is running. `done` runs on success; a failure lands in `error`.
    /// `false` when refused, and then `work` is never called: a call it would send is not sent.
    pub fn run<V, T, S, W, F, D>(
        &mut self,
        cx: &mut Context<V>,
        select: S,
        work: W,
        done: D,
    ) -> bool
    where
        V: 'static,
        T: 'static,
        S: Fn(&mut V) -> &mut Self + 'static,
        W: FnOnce(&mut Context<V>) -> F,
        F: Future<Output = Result<T, CallError>> + 'static,
        D: FnOnce(T, &mut V, &mut Context<V>) + 'static,
    {
        if self.pending {
            return false;
        }
        self.run_latest(cx, select, work, done);
        true
    }

    /// `run` whose `done` gets the window. A closed window counts as a gone view.
    pub fn run_in<V, T, F>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<V>,
        select: impl Fn(&mut V) -> &mut Self + 'static,
        work: impl FnOnce(&mut Context<V>) -> F,
        done: impl FnOnce(T, &mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> bool
    where
        V: 'static,
        T: 'static,
        F: Future<Output = Result<T, CallError>> + 'static,
    {
        if self.pending {
            return false;
        }
        let work = self.begin(cx, work);
        self.task = Some(cx.spawn_in(window, async move |owner, cx| {
            let result = work.await;
            owner
                .update_in(cx, |owner, window, cx| {
                    Self::settle(owner, cx, select, result, |value, owner, cx| {
                        done(value, owner, window, cx)
                    });
                })
                .ok();
        }));
        cx.notify();
        true
    }

    /// Drops the run in flight: nothing is delivered. A `held` work still runs to its end; only the
    /// wait is dropped.
    pub fn abort(&mut self) {
        self.task = None;
        self.pending = false;
    }

    /// Runs `work` and drops the run before it, which cancels that call; only the newest answer is
    /// ever delivered. A `held` work is not cancelled: only the wait for it is dropped.
    pub fn run_latest<V: 'static, T: 'static, F>(
        &mut self,
        cx: &mut Context<V>,
        select: impl Fn(&mut V) -> &mut Self + 'static,
        work: impl FnOnce(&mut Context<V>) -> F,
        done: impl FnOnce(T, &mut V, &mut Context<V>) + 'static,
    ) where
        F: Future<Output = Result<T, CallError>> + 'static,
    {
        let work = self.begin(cx, work);
        self.task = Some(cx.spawn(async move |owner, cx| {
            let result = work.await;
            owner
                .update(cx, |owner, cx| {
                    Self::settle(owner, cx, select, result, done);
                })
                .ok();
        }));
        cx.notify();
    }

    fn begin<V, F>(&mut self, cx: &mut Context<V>, work: impl FnOnce(&mut Context<V>) -> F) -> F {
        self.pending = true;
        self.reset();
        work(cx)
    }

    fn settle<V: 'static, T>(
        owner: &mut V,
        cx: &mut Context<V>,
        select: impl Fn(&mut V) -> &mut Self,
        result: Result<T, CallError>,
        done: impl FnOnce(T, &mut V, &mut Context<V>),
    ) {
        select(owner).pending = false;
        match result {
            Ok(value) => done(value, owner, cx),
            Err(error) => select(owner).fail(error),
        }
        cx.notify();
    }
}

/// Runs `work` to its end whoever still waits. `landed` always runs, before the waiter hears. A
/// failure nobody waits for is logged.
pub fn held<T, W, L>(
    cx: &App,
    work: W,
    landed: L,
) -> impl Future<Output = Result<T, CallError>> + use<T, W, L>
where
    T: 'static,
    W: Future<Output = Result<T, CallError>> + 'static,
    L: FnOnce(&Result<T, CallError>, &mut App) + 'static,
{
    let (answer, waiter) = async_channel::bounded(1);
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| landed(&result, cx));
        if let Err(unheard) = answer.try_send(result)
            && let Err(error) = unheard.into_inner()
        {
            log::warn("action", "unwaited write failed", Some(&error));
        }
    })
    .detach();
    async move {
        // Closed without an answer only when the app drops the task on its way out.
        waiter
            .recv()
            .await
            .unwrap_or_else(|_| Err(CallError::BackendGone(BackendGone::default())))
    }
}

/// The backend's refusal of a write whose base moved on.
pub fn is_conflict(error: &CallError) -> bool {
    matches!(error, CallError::Remote(wire) if wire.code == "E_CONFLICT")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{AppContext as _, Context, Entity, TestAppContext};
    use kira_backend::CallError;

    use super::{AsyncAction, held};

    struct Owner {
        action: AsyncAction,
        saved: Vec<u32>,
        sent: Rc<RefCell<Vec<u32>>>,
    }

    fn owner(cx: &mut TestAppContext) -> Entity<Owner> {
        cx.new(|_| Owner {
            action: AsyncAction::default(),
            saved: Vec::new(),
            sent: Rc::default(),
        })
    }

    fn start(
        cx: &mut TestAppContext,
        owner: &Entity<Owner>,
        value: u32,
        millis: u64,
        fail: bool,
    ) -> bool {
        let executor = cx.executor();
        owner.update(cx, |owner, cx| {
            let sent = owner.sent.clone();
            let work = move |_: &mut Context<Owner>| {
                sent.borrow_mut().push(value);
                async move {
                    executor.timer(Duration::from_millis(millis)).await;
                    if fail {
                        Err(CallError::Encode("no".into()))
                    } else {
                        Ok(value)
                    }
                }
            };
            owner.action.run(
                cx,
                |owner| &mut owner.action,
                work,
                move |value, owner, _| owner.saved.push(value),
            )
        })
    }

    #[gpui::test]
    fn one_run_at_a_time_and_a_failure_shows_text(cx: &mut TestAppContext) {
        let owner = owner(cx);
        assert!(start(cx, &owner, 1, 100, false));
        assert!(!start(cx, &owner, 2, 10, false));
        owner.read_with(cx, |o, _| {
            assert_eq!(*o.sent.borrow(), [1], "refused, not sent")
        });
        assert!(owner.read_with(cx, |o, _| o.action.pending()));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(owner.read_with(cx, |o, _| o.saved.clone()), [1]);
        assert!(start(cx, &owner, 3, 10, true));
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
        owner.read_with(cx, |o, _| {
            assert!(!o.action.pending());
            assert_eq!(o.action.error(), Some("call arguments: no"));
            assert_eq!(o.saved, [1]);
        });
    }

    #[gpui::test]
    fn the_latest_run_wins(cx: &mut TestAppContext) {
        let owner = owner(cx);
        for (value, millis) in [(1, 100), (2, 50)] {
            let executor = cx.executor();
            owner.update(cx, |owner, cx| {
                let work = async move {
                    executor.timer(Duration::from_millis(millis)).await;
                    Ok::<_, CallError>(value)
                };
                owner.action.run_latest(
                    cx,
                    |owner| &mut owner.action,
                    move |_| work,
                    move |value, owner, _| owner.saved.push(value),
                );
            });
        }
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(owner.read_with(cx, |o, _| o.saved.clone()), [2]);
    }

    #[derive(Clone, Default)]
    struct Seen {
        ended: Rc<RefCell<Vec<u32>>>,
        landed: Rc<RefCell<Vec<u32>>>,
    }

    fn start_held(
        cx: &mut TestAppContext,
        owner: &Entity<Owner>,
        seen: &Seen,
        value: u32,
        millis: u64,
        fail: bool,
    ) {
        let executor = cx.executor();
        let (ended, landed) = (seen.ended.clone(), seen.landed.clone());
        owner.update(cx, |owner, cx| {
            let work = async move {
                executor.timer(Duration::from_millis(millis)).await;
                ended.borrow_mut().push(value);
                if fail {
                    Err(CallError::Encode("no".into()))
                } else {
                    Ok(value)
                }
            };
            owner.action.run_latest(
                cx,
                |owner| &mut owner.action,
                move |cx| held(cx, work, move |_, _| landed.borrow_mut().push(value)),
                |value, owner, _| owner.saved.push(value),
            );
        });
    }

    fn settle(cx: &mut TestAppContext, millis: u64) {
        cx.executor().advance_clock(Duration::from_millis(millis));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn held_work_outlives_its_owner(cx: &mut TestAppContext) {
        let owner = owner(cx);
        let seen = Seen::default();
        start_held(cx, &owner, &seen, 1, 100, false);
        let saved = owner.downgrade();
        drop(owner);
        settle(cx, 100);
        assert!(saved.upgrade().is_none());
        assert_eq!(*seen.ended.borrow(), [1]);
        assert_eq!(*seen.landed.borrow(), [1]);
    }

    #[gpui::test]
    fn held_work_replaced_by_a_newer_run_still_lands(cx: &mut TestAppContext) {
        let owner = owner(cx);
        let seen = Seen::default();
        start_held(cx, &owner, &seen, 1, 100, false);
        start_held(cx, &owner, &seen, 2, 50, false);
        settle(cx, 200);
        assert_eq!(*seen.ended.borrow(), [2, 1]);
        assert_eq!(*seen.landed.borrow(), [2, 1]);
        assert_eq!(owner.read_with(cx, |o, _| o.saved.clone()), [2]);
    }

    #[gpui::test]
    fn an_aborted_answer_does_not_touch_the_next_run(cx: &mut TestAppContext) {
        let owner = owner(cx);
        let seen = Seen::default();
        start_held(cx, &owner, &seen, 1, 50, true);
        owner.update(cx, |o, _| o.action.abort());
        start_held(cx, &owner, &seen, 2, 100, false);
        settle(cx, 50);
        owner.read_with(cx, |o, _| {
            assert!(o.action.pending());
            assert_eq!(o.action.error(), None);
        });
        settle(cx, 50);
        owner.read_with(cx, |o, _| {
            assert!(!o.action.pending());
            assert_eq!(o.saved, [2]);
        });
        assert_eq!(*seen.landed.borrow(), [1, 2]);
    }
}

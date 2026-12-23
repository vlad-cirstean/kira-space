//! One backend write a view runs: pending flag and error text. The task lives in the action, so it
//! dies with its owner.

use std::future::Future;

use gpui::{Context, Task};
use kira_backend::CallError;
use kira_query::error::error_text;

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
    /// `false` when refused.
    pub fn run<V: 'static, T: 'static>(
        &mut self,
        cx: &mut Context<V>,
        select: impl Fn(&mut V) -> &mut Self + 'static,
        work: impl Future<Output = Result<T, CallError>> + 'static,
        done: impl FnOnce(T, &mut V, &mut Context<V>) + 'static,
    ) -> bool {
        if self.pending {
            return false;
        }
        self.start(cx, select, work, done);
        true
    }

    /// Runs `work` and drops the run before it, which cancels that call; only the newest answer is
    /// ever delivered.
    pub fn run_latest<V: 'static, T: 'static>(
        &mut self,
        cx: &mut Context<V>,
        select: impl Fn(&mut V) -> &mut Self + 'static,
        work: impl Future<Output = Result<T, CallError>> + 'static,
        done: impl FnOnce(T, &mut V, &mut Context<V>) + 'static,
    ) {
        self.start(cx, select, work, done);
    }

    /// Drops the run in flight: nothing is delivered.
    pub fn abort(&mut self) {
        self.task = None;
        self.pending = false;
    }

    fn start<V: 'static, T: 'static>(
        &mut self,
        cx: &mut Context<V>,
        select: impl Fn(&mut V) -> &mut Self + 'static,
        work: impl Future<Output = Result<T, CallError>> + 'static,
        done: impl FnOnce(T, &mut V, &mut Context<V>) + 'static,
    ) {
        self.pending = true;
        self.reset();
        self.task = Some(cx.spawn(async move |owner, cx| {
            let result = work.await;
            owner
                .update(cx, |owner, cx| {
                    let action = select(owner);
                    action.pending = false;
                    match result {
                        Ok(value) => done(value, owner, cx),
                        Err(error) => select(owner).fail(error),
                    }
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }
}

/// The backend's refusal of a write whose base moved on.
pub fn is_conflict(error: &CallError) -> bool {
    matches!(error, CallError::Remote(wire) if wire.code == "E_CONFLICT")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{AppContext as _, Entity, TestAppContext};
    use kira_backend::CallError;

    use super::AsyncAction;

    struct Owner {
        action: AsyncAction,
        saved: Vec<u32>,
    }

    fn owner(cx: &mut TestAppContext) -> Entity<Owner> {
        cx.new(|_| Owner {
            action: AsyncAction::default(),
            saved: Vec::new(),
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
            let work = async move {
                executor.timer(Duration::from_millis(millis)).await;
                if fail {
                    Err(CallError::Encode("no".into()))
                } else {
                    Ok(value)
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
                    work,
                    move |value, owner, _| owner.saved.push(value),
                );
            });
        }
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(owner.read_with(cx, |o, _| o.saved.clone()), [2]);
    }
}

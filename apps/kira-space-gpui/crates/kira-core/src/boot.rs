//! What runs before a window shows, and the state a window reads while it runs.

use std::rc::Rc;

use gpui::{App, Context, Task};

use crate::log;

/// The web app's two groups of start-up work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootPhase {
    /// Needed before the window mounts. A failure shows the boot error.
    BeforeMount,
    /// May fail alone; the failure is logged.
    Optional,
}

/// The work of a step. It can run again, for Retry.
pub type BootRun = Rc<dyn Fn(&mut App) -> Task<anyhow::Result<()>>>;

/// One piece of start-up work.
#[derive(Clone)]
pub struct BootStep {
    /// Names it in the log.
    pub name: &'static str,
    pub phase: BootPhase,
    pub run: BootRun,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootStatus {
    Running,
    Failed { step: &'static str, error: String },
    Ready,
}

impl BootStatus {
    /// Flips a failure back to running; `false` while a run goes or after success.
    pub fn restart<T: 'static>(&mut self, cx: &mut Context<T>) -> bool {
        if !matches!(self, Self::Failed { .. }) {
            return false;
        }
        *self = Self::Running;
        cx.notify();
        true
    }
}

/// Runs the steps and tells the windows how it went.
/// Registration order is run order inside a group.
pub struct Boot {
    steps: Vec<BootStep>,
    status: BootStatus,
    run: Option<Task<()>>,
}

impl Boot {
    /// Starts the steps at once.
    pub fn new(steps: Vec<BootStep>, cx: &mut Context<Self>) -> Self {
        let mut boot = Self {
            steps,
            status: BootStatus::Running,
            run: None,
        };
        boot.start(cx);
        boot
    }

    pub fn status(&self) -> &BootStatus {
        &self.status
    }

    /// Runs everything again after a failure. Does nothing while a run is going or after success.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if self.status.restart(cx) {
            self.start(cx);
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let (before, optional): (Vec<_>, Vec<_>) = self
            .steps
            .iter()
            .cloned()
            .partition(|step| step.phase == BootPhase::BeforeMount);
        self.run = Some(cx.spawn(async move |this, cx| {
            for step in &before {
                let task = cx.update(|cx| (step.run)(cx));
                if let Err(error) = task.await {
                    log::error("boot", step.name, Some(&error));
                    this.update(cx, |boot, cx| {
                        boot.status = BootStatus::Failed {
                            step: step.name,
                            error: format!("{error:#}"),
                        };
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            }
            if this
                .update(cx, |boot, cx| {
                    boot.status = BootStatus::Ready;
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            // Every optional step starts, then each failure is logged on its own.
            let started: Vec<_> = optional
                .iter()
                .map(|step| (step.name, cx.update(|cx| (step.run)(cx))))
                .collect();
            for (name, task) in started {
                if let Err(error) = task.await {
                    log::warn("boot", name, Some(&error));
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    type Calls = Rc<RefCell<Vec<&'static str>>>;

    fn step(name: &'static str, phase: BootPhase, fail: bool, calls: &Calls) -> BootStep {
        let calls = calls.clone();
        BootStep {
            name,
            phase,
            run: Rc::new(move |_| {
                calls.borrow_mut().push(name);
                Task::ready(if fail {
                    Err(anyhow::anyhow!("{name} broke"))
                } else {
                    Ok(())
                })
            }),
        }
    }

    #[gpui::test]
    fn an_optional_failure_leaves_the_others_and_the_mount(cx: &mut TestAppContext) {
        let calls = Calls::default();
        let steps = vec![
            step("a", BootPhase::BeforeMount, false, &calls),
            step("x", BootPhase::Optional, true, &calls),
            step("b", BootPhase::BeforeMount, false, &calls),
            step("y", BootPhase::Optional, false, &calls),
        ];
        let boot = cx.new(|cx| Boot::new(steps, cx));
        cx.run_until_parked();
        assert_eq!(*calls.borrow(), ["a", "b", "x", "y"]);
        assert_eq!(
            boot.read_with(cx, |b, _| b.status().clone()),
            BootStatus::Ready
        );
    }

    #[gpui::test]
    fn a_before_mount_failure_stops_the_rest_and_retry_runs_again(cx: &mut TestAppContext) {
        let calls = Calls::default();
        let fail = Rc::new(std::cell::Cell::new(true));
        let flaky = {
            let (calls, fail) = (calls.clone(), fail.clone());
            BootStep {
                name: "flaky",
                phase: BootPhase::BeforeMount,
                run: Rc::new(move |_| {
                    calls.borrow_mut().push("flaky");
                    Task::ready(if fail.get() {
                        Err(anyhow::anyhow!("down"))
                    } else {
                        Ok(())
                    })
                }),
            }
        };
        let steps = vec![
            flaky,
            step("after", BootPhase::BeforeMount, false, &calls),
            step("opt", BootPhase::Optional, false, &calls),
        ];
        let boot = cx.new(|cx| Boot::new(steps, cx));
        cx.run_until_parked();
        assert_eq!(*calls.borrow(), ["flaky"]);
        assert_eq!(
            boot.read_with(cx, |b, _| b.status().clone()),
            BootStatus::Failed {
                step: "flaky",
                error: "down".into()
            }
        );

        fail.set(false);
        boot.update(cx, |b, cx| b.retry(cx));
        cx.run_until_parked();
        assert_eq!(*calls.borrow(), ["flaky", "flaky", "after", "opt"]);
        assert_eq!(
            boot.read_with(cx, |b, _| b.status().clone()),
            BootStatus::Ready
        );
    }
}

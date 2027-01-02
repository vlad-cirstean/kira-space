use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use futures_util::future::{self, BoxFuture};
use kira_svc_scriptruns::error::RunError;
use kira_svc_scriptruns::model::{Claim, Planned, RunMode};
use kira_svc_scriptruns::seams::Replan;
use kira_wire::scriptruns::{RunArgs, StartArgs, Started};

/// Answers plans from a queue, and keeps what was asked.
#[derive(Default)]
pub(crate) struct FakeReplan {
    pub(crate) plans: Mutex<VecDeque<Result<Planned, RunError>>>,
    pub(crate) asked: Mutex<Vec<(RunArgs, RunMode)>>,
    pub(crate) started: Mutex<Vec<StartArgs>>,
    /// The conversations resumed.
    pub(crate) resumed: Mutex<Vec<String>>,
    /// Makes every resumed start fail.
    pub(crate) fails_resume: bool,
}

fn begun(run_id: String) -> Started {
    Started {
        run_id,
        terminal: None,
    }
}

impl Replan for FakeReplan {
    fn plan(&self, args: RunArgs, mode: RunMode) -> BoxFuture<'_, Result<Planned, RunError>> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push((args, mode));
        let mut plans = self.plans.lock().unwrap_or_else(PoisonError::into_inner);
        let next = plans.pop_front();
        let next = next.unwrap_or_else(|| Err(RunError::internal("no plan queued")));
        Box::pin(future::ready(next))
    }

    fn start(&self, args: StartArgs) -> BoxFuture<'_, Result<Started, RunError>> {
        let mut started = self.started.lock().unwrap_or_else(PoisonError::into_inner);
        started.push(args);
        let answer = begun(format!("run-{}", started.len()));
        Box::pin(future::ready(Ok(answer)))
    }

    fn claim<'a>(&'a self, planned: &'a mut Planned) -> BoxFuture<'a, Result<(), RunError>> {
        planned.claim = Some(Claim::new(|| {}));
        Box::pin(future::ready(Ok(())))
    }

    fn start_resumed(&self, planned: Planned) -> BoxFuture<'_, Result<Started, RunError>> {
        let mut resumed = self.resumed.lock().unwrap_or_else(PoisonError::into_inner);
        resumed.push(planned.resume);
        let answer = if self.fails_resume {
            Err(RunError::internal("no launch"))
        } else {
            Ok(begun(format!("resumed-{}", resumed.len())))
        };
        Box::pin(future::ready(answer))
    }
}

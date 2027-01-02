use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::{self, BoxFuture};
use kira_svc_agentmcp::tools::SpaceTools;
use kira_svc_scriptruns::model::Claim;
use kira_svc_scriptruns::seams::{TaskContext, Tasks};
use kira_svc_scripts::model::StoreError;
use kira_wire::scriptruns::TaskChoice;

/// A board with one answer for every task.
pub(crate) struct FakeTasks {
    pub(crate) tasks: Vec<TaskChoice>,
    pub(crate) context: TaskContext,
    pub(crate) busy: String,
    /// The branches claimed and not yet released.
    pub(crate) claimed: Arc<Mutex<Vec<String>>>,
    /// Smart runs on a task need the test's own `state` tool.
    pub(crate) tools: Arc<dyn SpaceTools>,
}

impl Tasks for FakeTasks {
    fn tasks(&self) -> Result<Vec<TaskChoice>, StoreError> {
        Ok(self.tasks.clone())
    }

    fn context(&self, _task_id: &str, _branch_id: &str) -> Result<TaskContext, StoreError> {
        Ok(self.context.clone())
    }

    fn claim<'a>(
        &'a self,
        _task_id: &'a str,
        branch_id: &'a str,
        _script_name: &'a str,
    ) -> BoxFuture<'a, Result<Claim, StoreError>> {
        let claimed = Arc::clone(&self.claimed);
        let branch = branch_id.to_owned();
        let mut held = claimed.lock().unwrap_or_else(PoisonError::into_inner);
        held.push(branch.clone());
        drop(held);
        let claim = Claim::new(move || {
            let mut held = claimed.lock().unwrap_or_else(PoisonError::into_inner);
            held.retain(|held| *held != branch);
        });
        Box::pin(future::ready(Ok(claim)))
    }

    fn busy(&self, _branch_id: &str) -> String {
        self.busy.clone()
    }

    fn tools(&self) -> Arc<dyn SpaceTools> {
        Arc::clone(&self.tools)
    }
}

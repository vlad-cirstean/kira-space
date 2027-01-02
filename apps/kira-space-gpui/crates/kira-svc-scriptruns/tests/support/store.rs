//! An in-memory run store with the semantics of the stored one.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use kira_svc_agentmcp::finish::Finish;
use kira_svc_scriptruns::seams::{
    KEEP_FINISHED, KEEP_LOG_LINES, LogQuery, LogSlice, RunStore, STATE_RUNNING, STATE_WAITING, Skip,
};
use kira_svc_scripts::model::StoreError;
use kira_wire::runoutcome::{Outcome, Source, Status};
use kira_wire::scriptruns::{LogChunk, LogPage, Run};

type Stored<T> = Result<T, StoreError>;

#[derive(Default)]
pub(crate) struct State {
    /// In insert order.
    pub(crate) runs: Vec<Run>,
    pub(crate) finishes: BTreeMap<String, Finish>,
    pub(crate) logs: BTreeMap<String, Vec<LogChunk>>,
    pub(crate) restore: Vec<String>,
    pub(crate) resume: BTreeMap<String, String>,
    /// Every append fails while set.
    pub(crate) refuse_logs: bool,
}

#[derive(Default)]
pub(crate) struct MemStore(pub(crate) Mutex<State>);

fn live(run: &Run) -> bool {
    run.state == STATE_RUNNING || run.state == STATE_WAITING
}

fn end(state: &mut State, at: usize, outcome: &Outcome, now: i64) -> Run {
    let run = &mut state.runs[at];
    run.state = outcome.status.0.to_string();
    run.outcome = Some(outcome.clone());
    run.finished_at = Some(now);
    let restart = outcome.source == Source::RESTART;
    run.resumable = restart && run.kind == "smart";
    if run.resumable {
        state.resume.insert(run.id.clone(), run.session_id.clone());
    } else {
        state.resume.remove(&run.id);
    }
    if restart {
        state.restore.push(run.id.clone());
    }
    run.clone()
}

impl MemStore {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn newest(&self, want: impl Fn(&Run) -> bool, limit: usize) -> Vec<Run> {
        let state = self.state();
        let found = state.runs.iter().rev().filter(|run| want(run));
        found.take(limit).cloned().collect()
    }

    fn finish(&self, want: impl Fn(&Run) -> bool, outcome: &Outcome, now: i64) -> Vec<Run> {
        let mut state = self.state();
        let matched: Vec<usize> = (0..state.runs.len())
            .filter(|&at| state.runs[at].state == STATE_RUNNING && want(&state.runs[at]))
            .collect();
        matched
            .into_iter()
            .map(|at| end(&mut state, at, outcome, now))
            .collect()
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Run)) {
        if let Some(run) = self.state().runs.iter_mut().find(|run| run.id == id) {
            change(run);
        }
    }
}

impl RunStore for MemStore {
    fn insert(&self, run: &Run) -> Stored<()> {
        self.state().runs.push(run.clone());
        Ok(())
    }

    fn get(&self, id: &str) -> Stored<Option<Run>> {
        Ok(self.newest(|run| run.id == id, 1).pop())
    }

    fn list(&self, limit: usize) -> Stored<Vec<Run>> {
        Ok(self.newest(|_| true, limit))
    }

    fn list_by_task(&self, task_id: &str, limit: usize) -> Stored<Vec<Run>> {
        Ok(self.newest(|run| run.task_id == task_id, limit))
    }

    fn live(&self) -> Stored<Vec<Run>> {
        Ok(self.newest(live, usize::MAX))
    }

    fn active(&self, script_id: &str, except: &str) -> Stored<Option<Run>> {
        let want = |run: &Run| run.script_id == script_id && run.id != except && live(run);
        Ok(self.newest(want, 1).pop())
    }

    fn running(&self, script_id: &str, task_id: &str, branch_id: &str) -> Stored<Option<Run>> {
        let want = |run: &Run| {
            run.script_id == script_id
                && run.task_id == task_id
                && run.branch_id == branch_id
                && run.state == STATE_RUNNING
        };
        Ok(self.newest(want, 1).pop())
    }

    fn running_script(&self, script_id: &str) -> Stored<Option<Run>> {
        let want = |run: &Run| run.script_id == script_id && run.state == STATE_RUNNING;
        Ok(self.newest(want, 1).pop())
    }

    fn running_terminals(&self) -> Stored<Vec<Run>> {
        let want = |run: &Run| {
            run.state == STATE_RUNNING && run.kind == "script" && !run.terminal_id.is_empty()
        };
        let mut found = self.newest(want, usize::MAX);
        found.reverse();
        Ok(found)
    }

    fn waiting(&self) -> Stored<Vec<Run>> {
        let mut found = self.newest(|run| run.state == STATE_WAITING, usize::MAX);
        found.reverse();
        Ok(found)
    }

    fn begin_waiting(&self, id: &str, run: &Run) -> Stored<bool> {
        let mut state = self.state();
        let waiting = state
            .runs
            .iter_mut()
            .find(|kept| kept.id == id && kept.state == STATE_WAITING);
        let Some(kept) = waiting else {
            return Ok(false);
        };
        *kept = Run {
            id: kept.id.clone(),
            created_at: kept.created_at,
            state: STATE_RUNNING.to_owned(),
            ..run.clone()
        };
        Ok(true)
    }

    fn skip_waiting(
        &self,
        which: Skip<'_>,
        reason: &str,
        source: Source,
        now: i64,
    ) -> Stored<Vec<Run>> {
        let outcome = Outcome {
            status: Status::SKIPPED,
            reason: reason.to_owned(),
            source,
            ..Outcome::default()
        };
        let mut state = self.state();
        let mut skipped = Vec::new();
        for run in &mut state.runs {
            let matched = match which {
                Skip::Run(id) => run.id == id,
                Skip::Script(id) => run.script_id == id,
                Skip::All => true,
            };
            if matched && run.state == STATE_WAITING {
                run.state = outcome.status.0.to_string();
                run.outcome = Some(outcome.clone());
                run.finished_at = Some(now);
                skipped.push(run.clone());
            }
        }
        Ok(skipped)
    }

    fn finish_by_run(&self, id: &str, outcome: &Outcome, now: i64) -> Stored<Option<Run>> {
        Ok(self.finish(|run| run.id == id, outcome, now).pop())
    }

    fn finish_by_terminal(
        &self,
        terminal_id: &str,
        outcome: &Outcome,
        now: i64,
    ) -> Stored<Option<Run>> {
        let want = |run: &Run| run.terminal_id == terminal_id;
        Ok(self.finish(want, outcome, now).pop())
    }

    fn fail_running(&self, outcome: &Outcome, now: i64, keep: &[String]) -> Stored<Vec<Run>> {
        Ok(self.finish(|run| !keep.contains(&run.id), outcome, now))
    }

    fn take_restore(&self) -> Stored<Vec<String>> {
        Ok(std::mem::take(&mut self.state().restore))
    }

    fn take_resume(&self, id: &str) -> Stored<Option<String>> {
        let taken = self.state().resume.remove(id);
        if taken.is_some() {
            self.change(id, |run| run.resumable = false);
        }
        Ok(taken)
    }

    fn restore_resume(&self, id: &str, session_id: &str) -> Stored<()> {
        self.state()
            .resume
            .insert(id.to_owned(), session_id.to_owned());
        self.change(id, |run| run.resumable = true);
        Ok(())
    }

    fn set_session_id(&self, id: &str, session_id: &str) -> Stored<()> {
        self.change(id, |run| session_id.clone_into(&mut run.session_id));
        Ok(())
    }

    fn set_finish(&self, id: &str, finish: &Finish) -> Stored<()> {
        self.state().finishes.insert(id.to_owned(), finish.clone());
        Ok(())
    }

    fn take_finish(&self, id: &str) -> Stored<Option<Finish>> {
        Ok(self.state().finishes.remove(id))
    }

    fn purge(&self) -> Stored<()> {
        let mut state = self.state();
        let finished = state.runs.iter().filter(|run| !live(run)).count();
        let mut drop = finished.saturating_sub(KEEP_FINISHED);
        let mut gone = Vec::new();
        state.runs.retain(|run| {
            if drop == 0 || live(run) {
                return true;
            }
            drop -= 1;
            gone.push(run.id.clone());
            false
        });
        for id in gone {
            state.logs.remove(&id);
        }
        Ok(())
    }

    fn append_logs(&self, run_id: &str, chunks: &[LogChunk]) -> Stored<()> {
        let mut state = self.state();
        if state.refuse_logs {
            return Err(StoreError::from("the log is refused"));
        }
        let lines = state.logs.entry(run_id.to_owned()).or_default();
        lines.extend_from_slice(chunks);
        let excess = lines.len().saturating_sub(KEEP_LOG_LINES);
        lines.drain(..excess);
        Ok(())
    }

    fn last_log_seq(&self, run_id: &str) -> Stored<i64> {
        let state = self.state();
        let last = state.logs.get(run_id).and_then(|lines| lines.last());
        Ok(last.map_or(0, |line| line.seq))
    }

    fn query_log(&self, run_id: &str, query: LogQuery<'_>) -> Stored<LogSlice> {
        let state = self.state();
        let lines = state.logs.get(run_id).map_or(&[][..], Vec::as_slice);
        let found: Vec<&LogChunk> = lines
            .iter()
            .filter(|line| line.text.contains(query.contains))
            .collect();
        let skip = if query.from_end {
            found.len().saturating_sub(query.limit)
        } else {
            0
        };
        Ok(LogSlice {
            matched: found.len(),
            chunks: found
                .into_iter()
                .skip(skip)
                .take(query.limit)
                .cloned()
                .collect(),
            truncated: lines.first().is_some_and(|line| line.seq > 1),
        })
    }

    fn read_log(&self, run_id: &str, after_seq: i64) -> Stored<LogPage> {
        let state = self.state();
        let lines = state.logs.get(run_id).map_or(&[][..], Vec::as_slice);
        Ok(LogPage {
            chunks: lines
                .iter()
                .filter(|line| line.seq > after_seq)
                .cloned()
                .collect(),
            truncated: lines.first().is_some_and(|line| line.seq > 1),
        })
    }
}

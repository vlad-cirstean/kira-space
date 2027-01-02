//! The runs of this process: why each was cancelled, what a quit does to them, who waits for one to
//! end, and what running one takes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use kira_base::clock::Clock;
use kira_base::mask::Masker;
use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::CORE_SCRIPT_RUN_ANSWERED_BODY;
use kira_messages::text::backend::{CoreScriptRunClosingBody, CoreScriptRunSmartCapBody};
use kira_process::run::Env;
use kira_process::text::Tail;
use kira_svc_agentcfg::servers::ServerSource;
use kira_svc_agentcfg::store::{Hermetic, Store as AgentSettingsStore};
use kira_svc_agents::registry::Selector;
use kira_svc_scripts::model::StoreError;
use kira_wire::Secret;
use kira_wire::scriptruns::Run;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::error::{ErrorKind, RunError};
use crate::seams::{Masks, RunStore, RunnerPlace, Scripts, Tasks, Told, Tools};
use crate::smart_plan::MAX_SMART_RUNS;

/// A terminal run's output kept for its failure tail.
const TERMINAL_TAIL_BYTES: usize = 64 << 10;
const TERMINAL_TAIL_LINES: usize = 40;

/// Which kind of child a run of this process drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Smart,
    Script,
}

/// Why a run was cancelled from outside; the first cause stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    User,
    Quit,
}

#[derive(Default)]
struct Entry {
    cancel: CancellationToken,
    cause: OnceLock<Cause>,
}

impl Entry {
    fn stop(&self, cause: Cause) {
        // A later cause changes nothing.
        self.cause.get_or_init(|| cause);
        self.cancel.cancel();
    }
}

struct Terminal {
    run_id: String,
    /// `None` for an adopted terminal run: its mask died with the process that started it, so no
    /// output is kept.
    tail: Option<(Arc<Tail>, Masker)>,
}

#[derive(Default)]
struct State {
    runs: BTreeMap<String, (Lane, Arc<Entry>)>,
    terminals: BTreeMap<String, Terminal>,
    closed: bool,
    keep_on_quit: bool,
}

impl State {
    fn smart(&self) -> usize {
        let smart = self.runs.values().filter(|(lane, _)| *lane == Lane::Smart);
        smart.count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Closing,
    SmartCap,
}

/// A terminal run that ended.
pub struct TerminalEnd {
    pub run_id: String,
    /// The last output lines, masked; empty when none was kept.
    pub tail: String,
}

/// The live runs of this process.
#[derive(Default)]
pub struct Live {
    state: Mutex<State>,
    left: watch::Sender<()>,
    ended: watch::Sender<()>,
}

impl Live {
    fn enrol_if(
        self: &Arc<Self>,
        run_id: &str,
        lane: Lane,
        capped: bool,
    ) -> Result<Enrolled, Refused> {
        let mut state = lock(&self.state);
        if state.closed {
            return Err(Refused::Closing);
        }
        if capped && lane == Lane::Smart && state.smart() >= MAX_SMART_RUNS {
            return Err(Refused::SmartCap);
        }
        let entry = Arc::new(Entry::default());
        state
            .runs
            .insert(run_id.to_owned(), (lane, Arc::clone(&entry)));
        Ok(Enrolled {
            live: Arc::clone(self),
            id: run_id.to_owned(),
            entry,
        })
    }

    /// Takes a new run, refusing one over the smart cap.
    pub fn enrol(self: &Arc<Self>, run_id: &str, lane: Lane) -> Result<Enrolled, Refused> {
        self.enrol_if(run_id, lane, true)
    }

    /// Takes a run an earlier process started, which the cap does not refuse.
    pub fn adopt(self: &Arc<Self>, run_id: &str, lane: Lane) -> Result<Enrolled, Refused> {
        self.enrol_if(run_id, lane, false)
    }

    /// Cancels a run as stopped by the user; false when this process does not drive it.
    pub fn stop(&self, run_id: &str) -> bool {
        let state = lock(&self.state);
        let found = state.runs.get(run_id);
        if let Some((_, entry)) = found {
            entry.stop(Cause::User);
        }
        found.is_some()
    }

    /// Says what a quit does to runs on the runner: `stop_all` ends them, else they keep running.
    /// Call it before [`Live::close`].
    pub fn begin_quit(&self, stop_all: bool) {
        lock(&self.state).keep_on_quit = !stop_all;
    }

    /// Takes no more runs, cancels each as ended by the quit and waits until all have left, so
    /// every end is recorded.
    pub async fn close(&self) {
        let mut left = self.left.subscribe();
        {
            let mut state = lock(&self.state);
            state.closed = true;
            for (_, entry) in state.runs.values() {
                entry.stop(Cause::Quit);
            }
        }
        while !lock(&self.state).runs.is_empty() {
            if left.changed().await.is_err() {
                return;
            }
        }
    }

    /// Whether a quit began, after which no run is taken.
    pub fn is_closed(&self) -> bool {
        lock(&self.state).closed
    }

    pub fn smart_running(&self) -> usize {
        lock(&self.state).smart()
    }

    /// The runs in flight, terminal runs included, sorted.
    pub fn ids(&self) -> Vec<String> {
        let state = lock(&self.state);
        let terminals = state.terminals.values().map(|term| term.run_id.clone());
        let mut ids: Vec<String> = state.runs.keys().cloned().chain(terminals).collect();
        ids.sort();
        ids
    }

    /// Changes whenever a run's end was recorded. A waiter subscribes before it reads the row.
    pub fn ends(&self) -> watch::Receiver<()> {
        self.ended.subscribe()
    }

    /// Tells the waiters that a run's end is recorded.
    pub fn ended(&self) {
        self.ended.send_replace(());
    }

    /// Follows the output of a terminal run. Without a `masker` no output is kept.
    pub fn track_terminal(&self, terminal_id: &str, run_id: &str, masker: Option<Masker>) {
        let tail = masker.map(|masker| (Arc::new(Tail::new(TERMINAL_TAIL_BYTES)), masker));
        let terminal = Terminal {
            run_id: run_id.to_owned(),
            tail,
        };
        lock(&self.state)
            .terminals
            .insert(terminal_id.to_owned(), terminal);
    }

    pub fn terminal_output(&self, terminal_id: &str, bytes: &[u8]) {
        let tail = {
            let state = lock(&self.state);
            let terminal = state.terminals.get(terminal_id);
            terminal.and_then(|term| term.tail.as_ref().map(|(tail, _)| Arc::clone(tail)))
        };
        if let Some(tail) = tail {
            tail.write(bytes);
        }
    }

    /// Ends the tracking of a terminal, so its run no longer counts as live.
    pub fn end_terminal(&self, terminal_id: &str) -> Option<TerminalEnd> {
        let terminal = lock(&self.state).terminals.remove(terminal_id)?;
        let tail = terminal.tail.map_or_else(String::new, |(tail, masker)| {
            masker.mask(&tail.lines(TERMINAL_TAIL_LINES)).into_owned()
        });
        Some(TerminalEnd {
            run_id: terminal.run_id,
            tail,
        })
    }
}

/// A run while this process drives it; dropping it takes it out of [`Live`].
pub struct Enrolled {
    live: Arc<Live>,
    id: String,
    entry: Arc<Entry>,
}

impl Enrolled {
    pub fn token(&self) -> &CancellationToken {
        &self.entry.cancel
    }

    pub fn cause(&self) -> Option<Cause> {
        self.entry.cause.get().copied()
    }

    /// Says whether a cancel is a quit that leaves the child on the runner running: never a stop
    /// or a timeout.
    pub fn detach_check(&self) -> Box<dyn Fn() -> bool + Send + Sync> {
        let live = Arc::clone(&self.live);
        let entry = Arc::clone(&self.entry);
        Box::new(move || lock(&live.state).keep_on_quit && entry.cause.get() == Some(&Cause::Quit))
    }
}

impl Drop for Enrolled {
    fn drop(&mut self) {
        lock(&self.live.state).runs.remove(&self.id);
        self.live.left.send_replace(());
    }
}

/// The rows of runs and who hears of them.
#[derive(Clone)]
pub struct Journal {
    pub store: Arc<dyn RunStore>,
    pub told: Arc<dyn Told>,
    pub live: Arc<Live>,
}

impl Journal {
    /// Tells of a changed row. The notifier picks the changes it words.
    pub fn tell(&self, run: &Run) {
        self.told.changed(run);
        self.told.notify(run);
    }

    /// Keeps the newest finished runs.
    pub fn purge(&self) {
        if let Err(error) = self.store.purge() {
            tracing::warn!(scope = "scriptruns", %error, "purge");
        }
    }

    /// Stores a run that is already over.
    pub fn record(&self, run: &Run) -> bool {
        if let Err(error) = self.store.insert(run) {
            tracing::warn!(scope = "scriptruns", %error, "record run");
            return false;
        }
        self.tell(run);
        self.purge();
        true
    }

    /// Stores `run` as running, as a new row or as the `existing` waiting one turned running. A
    /// waiting row answered elsewhere refuses the start.
    pub fn begin(&self, run: &Run, existing: bool) -> Result<(), RunError> {
        if !existing {
            self.store.insert(run)?;
            self.tell(run);
            return Ok(());
        }
        if !self.store.begin_waiting(&run.id, run)? {
            let text = CORE_SCRIPT_RUN_ANSWERED_BODY.text();
            return Err(RunError::new(ErrorKind::Conflict, text));
        }
        self.tell(run);
        self.told.prompt_closed(&run.id);
        Ok(())
    }

    /// Tells of the end a finish statement recorded; `None` means the run was already over.
    pub fn finished(&self, done: Result<Option<Run>, StoreError>) {
        match done {
            Ok(Some(run)) => {
                self.tell(&run);
                self.purge();
                self.live.ended();
            }
            Ok(None) => {}
            Err(error) => tracing::warn!(scope = "scriptruns", %error, "finish run"),
        }
    }

    /// Keeps the conversation id an agent assigned.
    pub fn set_session_id(&self, run_id: &str, session_id: &str) {
        if let Err(error) = self.store.set_session_id(run_id, session_id) {
            tracing::warn!(scope = "scriptruns", run = run_id, %error, "store session id");
            return;
        }
        if let Ok(Some(run)) = self.store.get(run_id) {
            self.tell(&run);
        }
    }
}

/// A time limit that replaces a script's own, with the words an outcome names it by.
#[derive(Clone, Debug)]
pub struct Limit {
    pub wait: Duration,
    pub text: String,
}

/// The app's agent context file of a launch.
pub type ContextFile = Arc<dyn Fn() -> Result<Option<PathBuf>, String> + Send + Sync>;

/// What driving a run takes.
pub struct Runs {
    pub journal: Journal,
    pub scripts: Arc<dyn Scripts>,
    /// `None`: no secret store, so a run stays in this process.
    pub masks: Option<Arc<dyn Masks>>,
    /// `None`: runs stay in this process.
    pub runner: Option<Arc<dyn RunnerPlace>>,
    pub tasks: Option<Arc<dyn Tasks>>,
    pub tools: Arc<dyn Tools>,
    /// Whether the MCP server keeps grants over a restart.
    pub stores_grants: bool,
    pub agents: Selector,
    pub servers: Arc<ServerSource>,
    /// `None`: a launch takes no app agent settings.
    pub settings: Option<Arc<AgentSettingsStore>>,
    pub context_file: Option<ContextFile>,
    /// `None` means on.
    pub hermetic: Option<Hermetic>,
    pub clock: Arc<dyn Clock>,
    /// `Space`, as outcome reasons name the app.
    pub app: String,
    /// The app's data folder.
    pub home: PathBuf,
    /// This process's environment.
    pub environ: Env,
    pub schedule_limit: Option<Limit>,
    pub smart_limit: Option<Limit>,
}

impl Runs {
    /// Milliseconds since the epoch.
    pub fn now(&self) -> i64 {
        self.clock.now().timestamp().as_millisecond()
    }

    pub fn live(&self) -> &Arc<Live> {
        &self.journal.live
    }

    pub(crate) fn refusal(&self, refused: Refused) -> RunError {
        match refused {
            Refused::Closing => {
                let text = CoreScriptRunClosingBody { app: &self.app };
                RunError::new(ErrorKind::Unavailable, text.to_string())
            }
            Refused::SmartCap => {
                let text = CoreScriptRunSmartCapBody {
                    max: &MAX_SMART_RUNS,
                };
                RunError::new(ErrorKind::Conflict, text.to_string())
            }
        }
    }

    /// The runner's MCP proxy port when a run can go there: it answers and a mask can be sealed.
    pub(crate) async fn runner_port(&self) -> Option<u16> {
        let runner = self.runner.as_ref()?;
        if self.masks.is_none() || !runner.ready() {
            return None;
        }
        runner.mcp_port().await
    }

    /// Seals a run's secret values; false keeps the run in this process.
    pub(crate) fn seal(&self, run_id: &str, values: &[Secret]) -> bool {
        let Some(masks) = &self.masks else {
            return false;
        };
        match masks.seal(run_id, values) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(scope = "scriptruns", run = run_id, %error, "seal run mask");
                false
            }
        }
    }

    pub(crate) fn drop_mask(&self, run_id: &str) {
        let Some(masks) = &self.masks else { return };
        if let Err(error) = masks.drop_mask(run_id) {
            tracing::warn!(scope = "scriptruns", run = run_id, %error, "drop run mask");
        }
    }
}

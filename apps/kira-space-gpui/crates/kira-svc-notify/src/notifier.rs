//! Which events become a note, and what a click on one does.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_base::text::cut_to;
use kira_messages::messages::catalog::backend::{
    NOTIFY_AGENT_FINISHED_BODY, NOTIFY_AGENT_NEEDS_INPUT_BODY, NOTIFY_AUTOMATION_BODY,
    NOTIFY_TEST_BODY, NOTIFY_TEST_TITLE,
};
use kira_messages::text::backend::{
    NotifyAgentFinishedTitle, NotifyAgentNeedsInputTitle, NotifyAutomationDoneTitle,
    NotifyAutomationFailedTitle, NotifyAutomationNeedsYouTitle, NotifyRecurringScriptFailedTitle,
};
use kira_svc_prompts::{Notes, Router, Windows};
use kira_svc_settings::SettingsService;
use kira_wire::bridge::ReportFocusArgs;
use kira_wire::hostcall::Notification;
use kira_wire::model::AgentSettings;
use kira_wire::prompts::Kind;
use lru::LruCache;

use crate::subjects::{AgentEvent, Clicked, EventKind, RunState, ScriptRun, Subjects};

/// The minimum gap between notes of one kind per terminal or run.
const COOLDOWN: Duration = Duration::from_secs(10);
const MAX_BODY_BYTES: usize = 200;
/// Of each map by terminal, run, window or note; the least used goes first.
const MAX_TRACKED: NonZeroUsize = NonZeroUsize::new(4096).unwrap();
const THREAD: &str = "kira-agents";

const FINISHED: &str = "finished";
const NEEDS_INPUT: &str = "needs-input";
const AUTOMATION: &str = "automation";
const TEST: &str = "test";

/// The kinds a prompt note can name.
const PROMPTS: [Kind; 11] = [
    Kind::SCHEDULE,
    Kind::GIT_CREDENTIAL,
    Kind::HANDOVER,
    Kind::MOBILE_PAIRING,
    Kind::UPDATE,
    Kind::QUIT,
    Kind::STOP_WORK,
    Kind::MASKING,
    Kind::MCP_HELD,
    Kind::APPROVAL,
    Kind::PREPARED,
];

struct State {
    /// What each window shows.
    focus: LruCache<String, ReportFocusArgs>,
    /// Terminals with an armed wake.
    wake: LruCache<String, ()>,
    /// Script runs seen running.
    running: LruCache<String, ()>,
    last: LruCache<String, Instant>,
}

impl State {
    fn new() -> Self {
        Self {
            focus: LruCache::new(MAX_TRACKED),
            wake: LruCache::new(MAX_TRACKED),
            running: LruCache::new(MAX_TRACKED),
            last: LruCache::new(MAX_TRACKED),
        }
    }

    fn admit(&mut self, key: &str, now: Instant) -> bool {
        if self
            .last
            .peek(key)
            .is_some_and(|at| now.duration_since(*at) < COOLDOWN)
        {
            return false;
        }
        self.last.put(key.to_owned(), now);
        true
    }
}

pub struct Notifier {
    windows: Arc<dyn Windows>,
    subjects: Arc<dyn Subjects>,
    notes: Arc<Notes>,
    router: Arc<Router>,
    settings: Arc<SettingsService>,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
}

impl Notifier {
    /// Its notes go out once the prompts service runs the lane of `notes`.
    pub fn new(
        windows: Arc<dyn Windows>,
        subjects: Arc<dyn Subjects>,
        notes: Arc<Notes>,
        router: Arc<Router>,
        settings: Arc<SettingsService>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        Arc::new(Self {
            windows,
            subjects,
            notes,
            router,
            settings,
            clock,
            state: Mutex::new(State::new()),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn prefs(&self) -> AgentSettings {
        self.settings.current().agent.clone()
    }

    pub(crate) fn report_focus(&self, report: ReportFocusArgs) {
        self.state().focus.put(report.window_key.clone(), report);
    }

    /// May block: it asks [`Subjects`] about the terminal.
    pub fn event(&self, event: AgentEvent) {
        // A subagent's hooks never move the main session, but its permission prompt needs the
        // person.
        if event.subagent && event.kind != EventKind::Notification {
            return;
        }
        let armed = {
            let mut state = self.state();
            match event.kind {
                EventKind::ToolStart => {
                    if event.wakes {
                        state.wake.put(event.terminal_id.clone(), ());
                    }
                    false
                }
                EventKind::Prompt | EventKind::SessionStart | EventKind::SessionEnd => {
                    state.wake.pop(&event.terminal_id);
                    false
                }
                EventKind::TurnEnd => state.wake.pop(&event.terminal_id).is_some(),
                EventKind::Notification | EventKind::Other => false,
            }
        };
        match event.kind {
            // A stop with background tasks left is not finished; the last one reports none.
            EventKind::TurnEnd if !armed && event.background == 0 => {
                self.terminal_note(FINISHED, &event);
            }
            EventKind::Notification if event.needs_input => {
                self.terminal_note(NEEDS_INPUT, &event);
            }
            _ => {}
        }
    }

    fn app_focused(&self) -> bool {
        let keys: Vec<String> = self
            .state()
            .focus
            .iter()
            .map(|(key, _)| key.clone())
            .collect();
        keys.iter().any(|key| self.windows.focused(key))
    }

    fn terminal_note(&self, kind: &'static str, event: &AgentEvent) {
        let prefs = self.prefs();
        let finished = kind == FINISHED;
        let wanted = if finished {
            prefs.notify_on_finished
        } else {
            prefs.notify_on_needs_input
        };
        if !prefs.notify_enabled || !wanted || (finished && self.app_focused()) {
            return;
        }
        let target = self.subjects.describe(&event.terminal_id, &event.cwd);
        let agent = if target.agent.is_empty() {
            "Agent"
        } else {
            &target.agent
        };
        let (agent, name) = (&agent, &target.name);
        let (title, fallback, message) = if finished {
            (
                NotifyAgentFinishedTitle { agent, name }.to_string(),
                NOTIFY_AGENT_FINISHED_BODY.text(),
                &event.last_assistant_message,
            )
        } else {
            (
                NotifyAgentNeedsInputTitle { agent, name }.to_string(),
                NOTIFY_AGENT_NEEDS_INPUT_BODY.text(),
                &event.message,
            )
        };
        let id = format!("{kind}:{}", event.terminal_id);
        let now = self.clock.instant();
        {
            let mut state = self.state();
            let watched = state.focus.peek(&target.window_key).is_some_and(|shown| {
                shown.focused
                    && ((!shown.active_terminal_id.is_empty()
                        && shown.active_terminal_id == event.terminal_id)
                        || (!target.task_id.is_empty()
                            && shown.module == "ade"
                            && shown.ade_task_id == target.task_id))
            });
            if watched || !state.admit(&id, now) {
                return;
            }
        }
        self.show(
            id,
            title,
            body(&prefs, message, fallback),
            &Clicked {
                kind: kind.to_owned(),
                terminal_id: event.terminal_id.clone(),
                window_key: target.window_key,
                record_id: target.record_id,
                task_id: target.task_id,
                script_run_id: String::new(),
            },
        );
    }

    /// A smart run notifies when it fails, blocks or ends, per settings, never when cancelled; a
    /// scheduled normal run only on failure. Only a run seen running notifies.
    pub fn script_run(&self, run: ScriptRun) {
        if !run.smart && !run.scheduled {
            return;
        }
        {
            let mut state = self.state();
            if run.state == RunState::Running {
                state.running.put(run.id, ());
                return;
            }
            if state.running.pop(&run.id).is_none() {
                return;
            }
        }
        let prefs = self.prefs();
        let name = &run.script_name;
        let title = match run.state {
            RunState::Failed if run.scheduled => {
                NotifyRecurringScriptFailedTitle { name }.to_string()
            }
            RunState::Failed => NotifyAutomationFailedTitle { name }.to_string(),
            RunState::Blocked if run.smart && prefs.notify_on_needs_input => {
                NotifyAutomationNeedsYouTitle { name }.to_string()
            }
            RunState::Done if run.smart && prefs.notify_on_run_ended => {
                NotifyAutomationDoneTitle { name }.to_string()
            }
            _ => return,
        };
        if !prefs.notify_enabled {
            return;
        }
        let detail = if run.reason.is_empty() {
            &run.summary
        } else {
            &run.reason
        };
        let id = format!("{AUTOMATION}:{}", run.id);
        let now = self.clock.instant();
        let reports: Vec<String> = self
            .state()
            .focus
            .iter()
            .filter(|(_, shown)| shown.focused && shown.active_script_run_id == run.id)
            .map(|(key, _)| key.clone())
            .collect();
        // A closed window's report says nothing.
        if reports.iter().any(|key| self.windows.registered(key)) || !self.state().admit(&id, now) {
            return;
        }
        let body = body(&prefs, detail, NOTIFY_AUTOMATION_BODY.text());
        self.show(
            id,
            title,
            body,
            &Clicked {
                kind: AUTOMATION.to_owned(),
                task_id: run.task_id,
                script_run_id: run.id,
                ..Clicked::default()
            },
        );
    }

    pub(crate) fn send_test(&self) {
        if !self.prefs().notify_enabled {
            return;
        }
        self.show(
            "test:kira".to_owned(),
            NOTIFY_TEST_TITLE.text().to_owned(),
            NOTIFY_TEST_BODY.text().to_owned(),
            &Clicked {
                kind: TEST.to_owned(),
                ..Clicked::default()
            },
        );
    }

    fn show(&self, id: String, title: String, body: String, clicked: &Clicked) {
        let data = [
            ("kind", &clicked.kind),
            ("terminalId", &clicked.terminal_id),
            ("windowKey", &clicked.window_key),
            ("recordId", &clicked.record_id),
            ("taskId", &clicked.task_id),
            ("scriptRunId", &clicked.script_run_id),
        ];
        self.notes.show(Notification {
            id,
            title,
            body,
            thread: THREAD.to_owned(),
            data: data
                .map(|(key, value)| (key.to_owned(), value.clone()))
                .into(),
        });
    }

    /// A click on any note of the app, by the data it was sent with. The data comes from outside:
    /// what it does not name raises a window and nothing more.
    pub async fn click(&self, data: &BTreeMap<String, String>) {
        let value = |key: &str| data.get(key).cloned().unwrap_or_default();
        let kind = value("kind");
        if value("source") == "prompt" {
            if let Some(kind) = PROMPTS.into_iter().find(|known| known.0 == kind) {
                return self.router.reveal(&kind).await;
            }
        } else if [FINISHED, NEEDS_INPUT, AUTOMATION].contains(&kind.as_str())
            && self.subjects.reveal(Clicked {
                kind,
                terminal_id: value("terminalId"),
                window_key: value("windowKey"),
                record_id: value("recordId"),
                task_id: value("taskId"),
                script_run_id: value("scriptRunId"),
            })
        {
            return;
        }
        match self.windows.main() {
            Some(key) => self.windows.focus(&key),
            // The window it opens comes to the front by itself.
            None => drop(self.windows.reopen().await),
        }
    }
}

fn body(prefs: &AgentSettings, message: &str, fallback: &str) -> String {
    if prefs.notify_include_message {
        let line = message.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            return cut_to(&line, MAX_BODY_BYTES, "").into_owned();
        }
    }
    fallback.to_owned()
}

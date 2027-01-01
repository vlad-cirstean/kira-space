//! The decisions of the notifier, with fake windows, a manual clock and the real note lane.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_backend::Backend;
use kira_base::clock::ManualClock;
use kira_base::sync::lock;
use kira_service::testkit;
use kira_service::{Ctx, Service};
use kira_svc_prompts::testkit::{self as prompts, Recorder, Screen};
use kira_svc_prompts::{Notes, PromptsService};
use kira_wire::hostcall::Notification;
use serde_json::{Value, json};

use crate::{
    AgentEvent, AgentNotifyService, Clicked, EventKind, Notifier, RunState, ScriptRun, Subjects,
    Target,
};

/// Every terminal is in window `w`, on task `k`.
#[derive(Default)]
struct Sessions(Mutex<Vec<Clicked>>);

impl Subjects for Sessions {
    fn describe(&self, _: &str, _: &str) -> Target {
        Target {
            name: "proj".to_owned(),
            window_key: "w".to_owned(),
            task_id: "k".to_owned(),
            ..Target::default()
        }
    }

    fn reveal(&self, note: Clicked) -> bool {
        lock(&self.0).push(note);
        true
    }
}

struct Rig {
    backend: Arc<dyn Backend>,
    ctx: Ctx,
    screen: Arc<Screen>,
    sessions: Arc<Sessions>,
    notifier: Arc<Notifier>,
    notes: Arc<Notes>,
    clock: Arc<ManualClock>,
    sent: Recorder,
}

impl Rig {
    fn new() -> Self {
        let prompts::Rig {
            settings,
            screen,
            notes,
            clock,
            router,
        } = prompts::rig().unwrap();
        screen.add("w", 0);
        let sessions = Arc::new(Sessions::default());
        let notifier = Notifier::new(
            screen.clone(),
            sessions.clone(),
            notes.clone(),
            router.clone(),
            settings.clone(),
            clock.clone(),
        );
        let (backend, ctx) = testkit::start(vec![
            settings as Arc<dyn Service>,
            PromptsService::new(router),
            AgentNotifyService::new(notifier.clone()),
        ])
        .unwrap();
        let sent = Recorder::serve(&*backend, Duration::ZERO);
        Self {
            backend,
            ctx,
            screen,
            sessions,
            notifier,
            notes,
            clock,
            sent,
        }
    }

    fn sent(&self) -> Vec<Notification> {
        self.sent.shown(&self.notes)
    }

    fn ids(&self) -> Vec<String> {
        self.sent().into_iter().map(|note| note.id).collect()
    }

    fn call(&self, method: &str, args: Value) {
        self.backend.call_raw(method, args).wait_blocking().unwrap();
    }

    fn report(&self, focused: bool, module: &str, terminal: &str, task: &str, run: &str) {
        let holder = if focused { "w" } else { "" };
        holder.clone_into(&mut lock(&self.screen.focused));
        self.call(
            "AgentNotifyService.ReportFocus",
            json!([{
                "windowKey": "w", "focused": focused, "module": module,
                "activeTerminalId": terminal, "adeTaskId": task, "activeScriptRunId": run,
            }]),
        );
    }

    fn event(&self, terminal: &str, kind: EventKind, set: impl FnOnce(&mut AgentEvent)) {
        let mut event = AgentEvent {
            terminal_id: terminal.to_owned(),
            kind,
            needs_input: kind == EventKind::Notification,
            ..AgentEvent::default()
        };
        set(&mut event);
        self.notifier.event(event);
    }
}

#[test]
fn which_events_become_a_note() {
    use EventKind::{Notification as Asks, Prompt, ToolStart, TurnEnd};
    let rig = Rig::new();
    let none: [&str; 0] = [];

    rig.event("1", ToolStart, |event| event.wakes = true);
    rig.event("1", TurnEnd, |_| {});
    rig.event("2", TurnEnd, |event| event.background = 1);
    rig.event("3", TurnEnd, |event| event.subagent = true);
    assert_eq!(rig.ids(), none);
    rig.event("1", Prompt, |_| {});
    rig.event("1", TurnEnd, |_| {});
    rig.event("3", Asks, |event| event.subagent = true);
    assert_eq!(rig.ids(), ["finished:1", "needs-input:3"]);

    // The person looks at the terminal, or at its task; a focused app silences "finished" only.
    rig.report(true, "terminal", "4", "", "");
    rig.event("4", Asks, |_| {});
    rig.report(true, "ade", "", "k", "");
    rig.event("5", Asks, |_| {});
    assert_eq!(rig.ids(), none);
    rig.report(true, "terminal", "other", "", "");
    rig.event("6", TurnEnd, |_| {});
    rig.event("6", Asks, |_| {});
    assert_eq!(rig.ids(), ["needs-input:6"]);
    rig.report(false, "terminal", "7", "", "");
    rig.event("7", TurnEnd, |_| {});
    assert_eq!(rig.ids(), ["finished:7"]);

    // One note per kind and terminal in ten seconds.
    rig.event("7", TurnEnd, |_| {});
    rig.clock.advance(Duration::from_secs(9));
    rig.event("7", TurnEnd, |_| {});
    assert_eq!(rig.ids(), none);
    rig.clock.advance(Duration::from_secs(1));
    rig.event("7", TurnEnd, |_| {});
    assert_eq!(rig.ids(), ["finished:7"]);

    // The agent's words, one line cut on a character, unless the person wants none.
    let words = |event: &mut AgentEvent| {
        event.last_assistant_message = format!("Done.\n  {}é", "x".repeat(193));
    };
    rig.event("8", TurnEnd, words);
    assert_eq!(rig.sent()[0].body, format!("Done. {}", "x".repeat(193)));
    rig.call(
        "SettingsService.Set",
        json!([{ "patch": { "agent": { "notifyIncludeMessage": false } } }]),
    );
    rig.event("9", TurnEnd, words);
    assert_eq!(rig.sent()[0].body, "Open Kira Space to read the reply.");
}

#[test]
fn which_script_runs_become_a_note() {
    let rig = Rig::new();
    let run = |id: &str, smart: bool, scheduled: bool, state: RunState| {
        for state in [RunState::Running, state] {
            rig.notifier.script_run(ScriptRun {
                id: id.to_owned(),
                smart,
                scheduled,
                state,
                ..ScriptRun::default()
            });
        }
    };
    rig.report(true, "ade", "", "", "shown");
    run("plain", false, false, RunState::Failed);
    run("scheduled", false, true, RunState::Failed);
    run("scheduled-done", false, true, RunState::Done);
    run("blocked", true, false, RunState::Blocked);
    run("cancelled", true, false, RunState::Cancelled);
    run("shown", true, false, RunState::Failed);
    rig.notifier.script_run(ScriptRun {
        id: "unseen".to_owned(),
        smart: true,
        state: RunState::Failed,
        ..ScriptRun::default()
    });
    assert_eq!(rig.ids(), ["automation:scheduled", "automation:blocked"]);
}

#[test]
fn a_click_outside_what_it_knows_only_raises() {
    let rig = Rig::new();
    let click = |pairs: &[(&str, &str)]| {
        let notifier = rig.notifier.clone();
        let data: BTreeMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        testkit::wait(&rig.ctx, async move { notifier.click(&data).await }).unwrap();
    };
    click(&[("source", "prompt"), ("kind", "nothing")]);
    click(&[("kind", "test")]);
    click(&[]);
    assert_eq!(rig.screen.focus_of(), ["w"; 3]);
    assert!(lock(&rig.sessions.0).is_empty());
    click(&[("kind", "finished"), ("terminalId", "t")]);
    // A known kind of prompt with none waiting does nothing.
    click(&[("source", "prompt"), ("kind", "update")]);
    assert_eq!(rig.screen.focus_of(), ["w"; 3]);
    assert_eq!(lock(&rig.sessions.0)[0].terminal_id, "t");
}

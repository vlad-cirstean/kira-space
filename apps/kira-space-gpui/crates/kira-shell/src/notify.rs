//! Tells the backend what this window shows, so that no note is raised for the viewed tab, and
//! shows what a clicked note names.

use std::collections::HashMap;

use gpui::{App, Context, Empty, Entity, Global, IntoElement, Render, Subscription, Window};
use kira_core::agents::FocusReport;
use kira_core::mode::{ModeStore, PERSIST_DELAY};
use kira_core::slices::SliceWindow;
use kira_core::tabs::kinds::{SCRIPT_RUN, TERMINAL};
use kira_core::tabs::store::TabsStore;
use kira_core::timer::Debounce;
use kira_core::workspace::{WorkspaceStore, is_repo_workspace};
use kira_query::hub;
use kira_wire::channels::{AGENT_REVEAL_TASK, AGENT_REVEAL_TERMINAL};

/// What this shell and the Agents module tell each other. Neither depends on the other: the app
/// carries it across.
#[derive(Default)]
pub struct AgentTasks {
    /// Tasks a clicked note asked to see, by window key.
    asked: HashMap<String, String>,
    /// The task each window's board has selected.
    shown: HashMap<String, String>,
}

impl Global for AgentTasks {}

impl AgentTasks {
    /// What was asked since the last call.
    pub fn take_asked(cx: &mut App) -> HashMap<String, String> {
        if cx.try_global::<Self>().is_none_or(|t| t.asked.is_empty()) {
            return HashMap::new();
        }
        std::mem::take(&mut cx.global_mut::<Self>().asked)
    }

    pub fn set_shown(shown: HashMap<String, String>, cx: &mut App) {
        if cx.try_global::<Self>().is_none_or(|t| t.shown != shown) {
            cx.default_global::<Self>().shown = shown;
        }
    }
}

pub(crate) struct AgentNotifyHost {
    key: String,
    mode: Entity<ModeStore>,
    tabs: Entity<TabsStore>,
    workspace: Entity<WorkspaceStore>,
    report: Debounce<Self>,
    sent: Option<FocusReport>,
    _subscriptions: Vec<Subscription>,
}

impl AgentNotifyHost {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let stores = &win.stores;
        let mut subscriptions = vec![
            cx.observe_in(&stores.mode, window, |this, _, window, cx| {
                this.changed(window, cx);
            }),
            cx.observe_in(&stores.tabs, window, |this, _, window, cx| {
                this.changed(window, cx);
            }),
            cx.observe_in(&stores.workspace, window, |this, _, window, cx| {
                this.changed(window, cx);
            }),
            cx.observe_window_activation(window, |this, window, cx| this.changed(window, cx)),
            cx.observe_window_visibility(window, |this, _, window, cx| this.changed(window, cx)),
            cx.observe_global_in::<AgentTasks>(window, |this, window, cx| {
                this.changed(window, cx);
            }),
        ];
        let handle = window.window_handle();
        let weak = cx.weak_entity();
        // A new backend has heard of no window in view.
        subscriptions.push({
            let weak = weak.clone();
            hub::on_resync(cx, move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        weak.update(cx, |this: &mut Self, cx| {
                            this.sent = None;
                            this.changed(window, cx);
                        })
                        .ok();
                    })
                    .ok();
            })
        });
        subscriptions.push(hub::subscribe(AGENT_REVEAL_TASK, cx, {
            let (weak, key) = (weak.clone(), win.key.clone());
            move |push, cx| {
                if push.reaches(&key, handle, cx) {
                    if let Ok(event) = push.payload {
                        cx.default_global::<AgentTasks>()
                            .asked
                            .insert(key.clone(), event.task_id);
                    }
                    weak.update(cx, |this, cx| {
                        this.mode.update(cx, |m, cx| m.set_mode("ade", cx));
                    })
                    .ok();
                }
            }
        }));
        let key = win.key.clone();
        subscriptions.push(hub::subscribe(
            AGENT_REVEAL_TERMINAL,
            cx,
            move |push, cx| {
                if !push.reaches(&key, handle, cx) {
                    return;
                }
                let Ok(event) = push.payload else { return };
                weak.update(cx, |this, cx| this.reveal_terminal(&event.terminal_id, cx))
                    .ok();
            },
        ));
        let mut host = Self {
            key: win.key.clone(),
            mode: stores.mode.clone(),
            tabs: stores.tabs.clone(),
            workspace: stores.workspace.clone(),
            report: Debounce::new(PERSIST_DELAY),
            sent: None,
            _subscriptions: subscriptions,
        };
        host.changed(window, cx);
        host
    }

    fn reveal_terminal(&mut self, id: &str, cx: &mut Context<Self>) {
        let tabs = self.tabs.read(cx);
        let Some(key) = tabs.tab(id).map(|tab| tabs.key_of(tab)) else {
            return;
        };
        if key == "automations" {
            self.mode.update(cx, |m, cx| m.set_mode("automations", cx));
        } else {
            if is_repo_workspace(&key) {
                self.workspace
                    .update(cx, |w, cx| w.activate_workspace(&key, cx));
            }
            self.mode.update(cx, |m, cx| m.set_mode("git", cx));
        }
        self.tabs.update(cx, |t, cx| t.activate(id, cx));
    }

    fn shown(&self, window: &Window, cx: &Context<Self>) -> FocusReport {
        let module = self.mode.read(cx).active().to_owned();
        let tabs = self.tabs.read(cx);
        let visible = self.workspace.read(cx).visible_workspace(cx);
        let tab = tabs.active_id(&visible).and_then(|id| tabs.tab(id));
        let terminal = tab.filter(|tab| module != "ade" && tab.kind == TERMINAL);
        let run = tab.filter(|tab| module == "automations" && tab.kind == SCRIPT_RUN);
        FocusReport {
            focused: window.is_window_active() && window.is_visible(),
            active_terminal_id: terminal.map(|tab| tab.id.clone()).unwrap_or_default(),
            ade_task_id: cx
                .try_global::<AgentTasks>()
                .filter(|_| module == "ade")
                .and_then(|tasks| tasks.shown.get(&self.key).cloned())
                .unwrap_or_default(),
            active_script_run_id: run
                .and_then(|tab| tab.state.get("runId")?.as_str())
                .unwrap_or_default()
                .to_owned(),
            module,
        }
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let report = self.shown(window, cx);
        if self.sent.as_ref() == Some(&report) {
            // Back to what was sent: what waits would undo that.
            self.report.cancel();
            return;
        }
        self.report.call(cx, move |this, cx| {
            report.send(&this.key, cx);
            this.sent = Some(report.clone());
        });
    }
}

impl Render for AgentNotifyHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

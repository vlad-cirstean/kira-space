//! Agent sessions and the activity of each Claude Code tab, reduced from the hook event stream.

use std::collections::BTreeMap;

use gpui::{App, Context, Subscription};
use kira_query::hydrate::{Hydrated, hydrate};
use kira_query::{client, hub};
use kira_wire::agentusage::Snapshot as UsageSnapshot;
use kira_wire::bridge::{
    AGENT_NOTIFY_SERVICE_REPORT_FOCUS, AGENT_USAGE_SERVICE_GET, AgentSessionWire,
    AgentSessionsEvent, ReportFocusArgs, TERMINAL_SERVICE_AGENT_SESSIONS,
};
use kira_wire::channels::{AGENT_EVENT, AGENT_SESSIONS, AGENT_USAGE};
use kira_wire::harness::{AgentEvent, EventKind};

use crate::clock::Clock;
use crate::log;

pub const MAX_RUNNING_TOOLS: usize = 64;

/// A tool whose PreToolUse arms `wake_armed`, so a following Stop reads as waiting. A background
/// `Bash` cannot: its input is never decoded.
const WAKE_TOOLS: [&str; 2] = ["Monitor", "ScheduleWakeup"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Working,
    Attention,
    Waiting,
}

/// One tab's current activity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentActivity {
    pub phase: Phase,
    /// Tool use ids, insertion-ordered, capped at [`MAX_RUNNING_TOOLS`].
    pub running_tools: Vec<String>,
    pub tool_name: Option<String>,
    pub message: Option<String>,
    pub session_id: Option<String>,
    pub wake_armed: bool,
    /// Receipt time in ms of the latest event, even one that leaves the phase unchanged.
    pub at: i64,
    pub background: i64,
}

fn non_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

fn empty_activity(session_id: Option<String>, now: i64) -> AgentActivity {
    AgentActivity {
        session_id,
        at: now,
        ..AgentActivity::default()
    }
}

fn reduce_notification(base: AgentActivity, event: &AgentEvent, now: i64) -> AgentActivity {
    // An idle session needs no input: keep the phase and the message.
    if event.notification_type == "idle_prompt" || event.notification_type == "auth_success" {
        return AgentActivity { at: now, ..base };
    }
    // A permission prompt arrives during a tool call, so running tools stay.
    AgentActivity {
        phase: Phase::Attention,
        message: non_empty(&event.message),
        at: now,
        ..base
    }
}

/// Each hook is its own process, so a PostToolUse can arrive before its PreToolUse. Pure: `now`
/// is injected.
pub fn reduce_agent_activity(
    prev: Option<&AgentActivity>,
    event: &AgentEvent,
    now: i64,
) -> AgentActivity {
    let base = prev
        .cloned()
        .unwrap_or_else(|| empty_activity(non_empty(&event.session_id), now));
    let kind = &event.event;
    if !event.agent_id.is_empty() {
        // A subagent moves the main phase only for what needs the user.
        if *kind == EventKind::SUBAGENT_STOP {
            return AgentActivity {
                background: event.background,
                at: now,
                ..base
            };
        }
        if *kind == EventKind::NOTIFICATION {
            return reduce_notification(base, event, now);
        }
        if *kind == EventKind::POST_TOOL_USE && base.phase == Phase::Attention {
            return AgentActivity {
                phase: Phase::Working,
                at: now,
                ..base
            };
        }
        return AgentActivity { at: now, ..base };
    }
    if *kind == EventKind::SESSION_START {
        // Resets: rerunning `claude` in the same tab starts clean.
        empty_activity(non_empty(&event.session_id), now)
    } else if *kind == EventKind::USER_PROMPT_SUBMIT {
        AgentActivity {
            phase: Phase::Working,
            message: None,
            wake_armed: false,
            at: now,
            ..base
        }
    } else if *kind == EventKind::PRE_TOOL_USE {
        let mut running_tools = base.running_tools;
        if !running_tools.contains(&event.tool_use_id) {
            running_tools.push(event.tool_use_id.clone());
            if running_tools.len() > MAX_RUNNING_TOOLS {
                running_tools.remove(0);
            }
        }
        AgentActivity {
            phase: Phase::Working,
            running_tools,
            tool_name: Some(event.tool_name.clone()),
            wake_armed: base.wake_armed || WAKE_TOOLS.contains(&event.tool_name.as_str()),
            at: now,
            ..base
        }
    } else if *kind == EventKind::POST_TOOL_USE {
        // Pairs by id, never a depth counter; an unmatched id is a no-op.
        let mut running_tools = base.running_tools;
        running_tools.retain(|id| *id != event.tool_use_id);
        let phase = if base.phase == Phase::Attention {
            Phase::Working
        } else {
            base.phase
        };
        AgentActivity {
            phase,
            running_tools,
            at: now,
            ..base
        }
    } else if *kind == EventKind::NOTIFICATION {
        reduce_notification(base, event, now)
    } else if *kind == EventKind::STOP {
        // Clearing the rest heals a session that lost a PostToolUse.
        AgentActivity {
            phase: if base.wake_armed {
                Phase::Waiting
            } else {
                Phase::Idle
            },
            running_tools: Vec::new(),
            tool_name: None,
            message: None,
            wake_armed: false,
            background: event.background,
            at: now,
            ..base
        }
    } else if *kind == EventKind::SESSION_END {
        AgentActivity {
            background: 0,
            at: now,
            ..base
        }
    } else {
        AgentActivity { at: now, ..base }
    }
}

/// Running agent sessions and their activity. The backend is the only writer.
#[derive(Default)]
pub struct AgentSessions {
    pub sessions: Vec<AgentSessionWire>,
    /// By terminal id. Only events add an entry; a session list prunes it.
    activity: BTreeMap<String, AgentActivity>,
    /// A session list pushed since the snapshot was asked for; the snapshot is older then.
    pushed: bool,
    subscriptions: Vec<Subscription>,
}

impl AgentSessions {
    /// Replaces the list and drops the activity of unlisted terminals, so a killed tab's activity
    /// goes without a SessionEnd.
    pub fn apply_sessions(&mut self, event: AgentSessionsEvent) {
        self.activity
            .retain(|id, _| event.sessions.iter().any(|s| s.terminal_id == *id));
        self.sessions = event.sessions;
    }

    /// SessionEnd drops the entry: an activity cannot say "no entry".
    pub fn apply_event(&mut self, event: &AgentEvent, now: i64) {
        if event.event == EventKind::SESSION_END {
            self.activity.remove(&event.terminal_id);
            return;
        }
        let next = reduce_agent_activity(self.activity.get(&event.terminal_id), event, now);
        self.activity.insert(event.terminal_id.clone(), next);
    }

    pub fn activity_for(&self, terminal_id: &str) -> Option<&AgentActivity> {
        self.activity.get(terminal_id)
    }

    /// Follows both channels, then loads the snapshot for a window opened after sessions started.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let sessions = hub::subscribe(AGENT_SESSIONS, cx, {
            let weak = weak.clone();
            move |push, cx| {
                if let Ok(event) = push.payload {
                    weak.update(cx, |this, cx| {
                        this.pushed = true;
                        this.apply_sessions(event);
                        cx.notify();
                    })
                    .ok();
                }
            }
        });
        let events = hub::subscribe(AGENT_EVENT, cx, {
            let weak = weak.clone();
            move |push, cx| {
                if let Ok(event) = push.payload {
                    let now = Clock::now(cx).as_millisecond();
                    weak.update(cx, |this, cx| {
                        this.apply_event(&event, now);
                        cx.notify();
                    })
                    .ok();
                }
            }
        });
        self.subscriptions = vec![sessions, events];
        self.pushed = false;
        let call = client::call(TERMINAL_SERVICE_AGENT_SESSIONS, [], cx);
        cx.spawn(async move |this, cx| {
            match call.wait().await {
                Ok(snapshot) => {
                    this.update(cx, |this, cx| {
                        if !this.pushed {
                            this.apply_sessions(snapshot);
                            cx.notify();
                        }
                    })
                    .ok();
                }
                Err(error) => log::warn("agents", "cannot load agent sessions", Some(&error)),
            };
        })
        .detach();
    }
}

/// Claude Code limits for the status bar; the backend pushes each change. The caller polls
/// every minute while [`usage_enabled`], which covers a rate-limited push.
pub fn follow_usage(cx: &mut App) -> Hydrated<UsageSnapshot> {
    hydrate(AGENT_USAGE, AGENT_USAGE_SERVICE_GET, [], cx)
}

/// Usage shows in the ADE module with the setting on.
pub fn usage_enabled(ade_active: bool, setting_on: bool) -> bool {
    ade_active && setting_on
}

/// What this window shows, so the backend suppresses notes for the viewed tab. Send on change,
/// debounced by the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusReport {
    /// Window focused and its document visible.
    pub focused: bool,
    pub module: String,
    pub active_terminal_id: String,
    pub ade_task_id: String,
    pub active_script_run_id: String,
}

impl FocusReport {
    pub fn send(&self, window_key: &str, cx: &App) {
        let call = client::call(
            AGENT_NOTIFY_SERVICE_REPORT_FOCUS,
            (ReportFocusArgs {
                window_key: window_key.to_owned(),
                focused: self.focused,
                module: self.module.clone(),
                active_terminal_id: self.active_terminal_id.clone(),
                ade_task_id: self.ade_task_id.clone(),
                active_script_run_id: self.active_script_run_id.clone(),
            },),
            cx,
        );
        cx.spawn(async move |_| {
            if let Err(error) = call.wait().await {
                log::warn("agentNotify", "cannot report focus", Some(&error));
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: EventKind) -> AgentEvent {
        AgentEvent {
            terminal_id: "t".into(),
            event: kind,
            ..AgentEvent::default()
        }
    }

    fn tool(kind: EventKind, name: &str, id: &str) -> AgentEvent {
        AgentEvent {
            tool_name: name.into(),
            tool_use_id: id.into(),
            ..ev(kind)
        }
    }

    #[test]
    fn post_before_pre_leaves_no_stuck_tool() {
        let a = reduce_agent_activity(None, &tool(EventKind::POST_TOOL_USE, "Bash", "1"), 1);
        assert!(a.running_tools.is_empty());
        let a = reduce_agent_activity(Some(&a), &tool(EventKind::PRE_TOOL_USE, "Bash", "1"), 2);
        assert_eq!(a.running_tools, ["1"]);
        let a = reduce_agent_activity(Some(&a), &tool(EventKind::POST_TOOL_USE, "Bash", "1"), 3);
        assert!(a.running_tools.is_empty());
        assert_eq!(a.phase, Phase::Working);
    }

    #[test]
    fn running_tools_cap_drops_oldest() {
        let mut a = None;
        for i in 0..70 {
            let next = reduce_agent_activity(
                a.as_ref(),
                &tool(EventKind::PRE_TOOL_USE, "X", &i.to_string()),
                i,
            );
            a = Some(next);
        }
        let tools = a.unwrap().running_tools;
        assert_eq!(tools.len(), MAX_RUNNING_TOOLS);
        assert_eq!(tools[0], "6");
    }

    #[test]
    fn wake_tool_makes_stop_waiting_and_prompt_disarms() {
        let a = reduce_agent_activity(None, &tool(EventKind::PRE_TOOL_USE, "Monitor", "1"), 1);
        let stopped = reduce_agent_activity(Some(&a), &ev(EventKind::STOP), 2);
        assert_eq!(stopped.phase, Phase::Waiting);
        assert!(!stopped.wake_armed);
        let a = reduce_agent_activity(Some(&a), &ev(EventKind::USER_PROMPT_SUBMIT), 3);
        let stopped = reduce_agent_activity(Some(&a), &ev(EventKind::STOP), 4);
        assert_eq!(stopped.phase, Phase::Idle);
    }

    #[test]
    fn notification_attention_keeps_tools_and_idle_prompt_does_not() {
        let a = reduce_agent_activity(None, &tool(EventKind::PRE_TOOL_USE, "Bash", "1"), 1);
        let ask = AgentEvent {
            notification_type: "permission_prompt".into(),
            message: "ok?".into(),
            ..ev(EventKind::NOTIFICATION)
        };
        let a = reduce_agent_activity(Some(&a), &ask, 2);
        assert_eq!(a.phase, Phase::Attention);
        assert_eq!(a.running_tools, ["1"]);
        let idle = AgentEvent {
            notification_type: "idle_prompt".into(),
            ..ev(EventKind::NOTIFICATION)
        };
        let b = reduce_agent_activity(Some(&a), &idle, 3);
        assert_eq!(b.phase, Phase::Attention);
        assert_eq!(b.message.as_deref(), Some("ok?"));
        let done = reduce_agent_activity(Some(&a), &tool(EventKind::POST_TOOL_USE, "Bash", "1"), 4);
        assert_eq!(done.phase, Phase::Working);
    }

    #[test]
    fn subagent_events_move_phase_only_for_attention() {
        let a = reduce_agent_activity(None, &ev(EventKind::USER_PROMPT_SUBMIT), 1);
        let sub = AgentEvent {
            agent_id: "s".into(),
            background: 2,
            ..ev(EventKind::SUBAGENT_STOP)
        };
        let a = reduce_agent_activity(Some(&a), &sub, 2);
        assert_eq!((a.phase, a.background), (Phase::Working, 2));
        let sub_stop = AgentEvent {
            agent_id: "s".into(),
            ..ev(EventKind::STOP)
        };
        assert_eq!(
            reduce_agent_activity(Some(&a), &sub_stop, 3).phase,
            Phase::Working
        );
    }

    #[test]
    fn sessions_prune_activity_and_session_end_drops_entry() {
        let mut store = AgentSessions::default();
        store.apply_event(&ev(EventKind::USER_PROMPT_SUBMIT), 1);
        assert!(store.activity_for("t").is_some());
        store.apply_sessions(AgentSessionsEvent::default());
        assert!(store.activity_for("t").is_none());
        store.apply_event(&ev(EventKind::USER_PROMPT_SUBMIT), 2);
        store.apply_event(&ev(EventKind::SESSION_END), 3);
        assert!(store.activity_for("t").is_none());
    }
}

//! The status bar's count of running agents, hidden at zero; a press opens the most urgent one.

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Subscription,
    Window, div,
};
use kira_ade_state::activity::{ActivityKind, activity_kind, count_kinds, held_uncovered};
use kira_core::agents::AgentSessions;
use kira_core::clock::Clock;
use kira_core::mode::ModeStore;
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Arg, format};
use kira_query::query::Answer as _;
use kira_query::{
    client::{self, Keep},
    hub,
    query::Query,
};
use kira_ui::controls::{ButtonSize, ButtonVariant, Tone, action_button};
use kira_ui::mark::text;
use kira_ui::overlay::tooltip_card;
use kira_wire::NoArgs;
use kira_wire::adewire::{FocusSessionArgs, Session, SessionsResult};
use kira_wire::approvals::Item;
use kira_wire::bridge::{
    ADE_TASK_SERVICE_FOCUS_SESSION, ADE_TASK_SERVICE_SESSIONS, APPROVALS_SERVICE_LIST,
    MOBILE_ACCESS_SERVICE_LAUNCH_OPENED, MobileLaunchOpenedArgs, WindowOpenLaunchEvent,
};
use kira_wire::channels::{ADETASK_OPEN_SESSION, MOBILE_OPEN_LAUNCH};

use crate::BoardTasks;
use crate::plan::launch_agent_terminal;
use crate::text::keyed;

pub(crate) struct AgentsItem {
    sessions: Option<Query<SessionsResult>>,
    approvals: Option<Query<Vec<Item>>>,
    hooks: Entity<AgentSessions>,
    mode: Entity<ModeStore>,
    window_key: String,
    _subscriptions: Vec<Subscription>,
}

impl AgentsItem {
    pub(crate) fn new(win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let method: kira_wire::Method<NoArgs, SessionsResult> = ADE_TASK_SERVICE_SESSIONS;
        let sessions = Query::open(method, &[(); 0], Keep::Idle, cx);
        let method: kira_wire::Method<NoArgs, Vec<Item>> = APPROVALS_SERVICE_LIST;
        let approvals = Query::open(method, &[(); 0], Keep::Idle, cx);
        let hooks = cx.new(|cx| {
            let mut hooks = AgentSessions::default();
            hooks.follow(cx);
            hooks
        });
        let mut subscriptions = vec![cx.observe(&hooks, |_, _, cx| cx.notify())];
        // Here, as this item lives in every window before its board is first shown.
        let (mode, window_key) = (win.stores.mode.clone(), win.key.clone());
        subscriptions.push(hub::subscribe(ADETASK_OPEN_SESSION, cx, move |push, cx| {
            if let Ok(event) = push.payload {
                mode.update(cx, |mode, cx| mode.set_mode("ade", cx));
                BoardTasks::ask_session(window_key.clone(), event.task_id, event.session_id, cx);
            }
        }));
        let window_key = win.key.clone();
        let this = cx.weak_entity();
        subscriptions.push(hub::subscribe(MOBILE_OPEN_LAUNCH, cx, move |push, cx| {
            if push.window.as_deref().is_some_and(|w| w != window_key) {
                return;
            }
            if let Ok(event) = push.payload {
                this.update(cx, |this, cx| this.open_phone_launch(event, cx))
                    .ok();
            }
        }));
        subscriptions.extend(sessions.as_ref().map(|query| query.observe(cx)));
        subscriptions.extend(approvals.as_ref().map(|query| query.observe(cx)));
        Self {
            sessions,
            approvals,
            hooks,
            mode: win.stores.mode.clone(),
            window_key: win.key.clone(),
            _subscriptions: subscriptions,
        }
    }

    /// Opens a phone's launch and answers the server, which holds the phone until it runs.
    fn open_phone_launch(&mut self, event: WindowOpenLaunchEvent, cx: &mut Context<Self>) {
        let window_key = self.window_key.clone();
        let opened = launch_agent_terminal(&event.launch, &window_key, cx);
        cx.spawn(async move |_, cx| {
            let failure = opened.await.err().unwrap_or_default();
            cx.update(|cx| {
                if failure.is_empty() && !event.background {
                    BoardTasks::ask_session(window_key, event.task_id, event.launch.session_id, cx);
                }
                let args = MobileLaunchOpenedArgs {
                    terminal_id: event.launch.terminal_id,
                    error: failure,
                };
                let call = client::call(MOBILE_ACCESS_SERVICE_LAUNCH_OPENED, (args,), cx);
                // The phone gives up waiting on its own when the answer cannot be delivered.
                cx.spawn(async move |_| call.wait().await).detach();
            });
        })
        .detach();
    }

    /// The running sessions, and the tasks asking through none of them.
    fn running(&self, cx: &App) -> (Vec<Session>, Vec<String>) {
        let queue = self.approvals.as_ref().and_then(|q| q.state(cx).data);
        let queue = queue.map_or(&[][..], Vec::as_slice);
        let mut sessions = self.sessions.data(cx).map_or_else(Vec::new, |data| {
            crate::plan::live_sessions(&data.sessions, self.hooks.read(cx), queue)
        });
        sessions.retain(|s| s.state == "running");
        let held = held_uncovered(&sessions, queue);
        (sessions, held)
    }
}

/// Of the `top` kind, the session waiting longest.
fn most_urgent(running: &[Session], top: ActivityKind) -> Option<&Session> {
    running
        .iter()
        .filter(|s| activity_kind(s) == top)
        .min_by(|a, b| (a.last_active_at, &a.id).cmp(&(b.last_active_at, &b.id)))
}

/// Switches to the agents module and opens the task.
fn open_task(task_id: String, mode: &Entity<ModeStore>, window_key: String, cx: &mut App) {
    mode.update(cx, |mode, cx| mode.set_mode("ade", cx));
    BoardTasks::ask(window_key, task_id, cx);
}

/// Switches to the agents module and brings the session up: the window holding its terminal
/// focuses it, else its task opens here.
fn open(session: &Session, mode: &Entity<ModeStore>, window_key: String, cx: &mut App) {
    mode.update(cx, |mode, cx| mode.set_mode("ade", cx));
    let call = client::call(
        ADE_TASK_SERVICE_FOCUS_SESSION,
        (FocusSessionArgs {
            session_id: session.id.clone(),
            task_id: session.task_id.clone(),
        },),
        cx,
    );
    let (task_id, session_id) = (session.task_id.clone(), session.id.clone());
    cx.spawn(async move |cx| match call.wait().await {
        Ok(true) => {}
        Ok(false) => {
            cx.update(|cx| BoardTasks::ask_session(window_key, task_id, session_id, cx));
        }
        Err(error) => kira_core::log::warn("ade", "cannot focus the session", Some(&error)),
    })
    .detach();
}

impl Render for AgentsItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (running, held) = self.running(cx);
        let asking = std::iter::repeat_n(ActivityKind::Input, held.len());
        let kinds = count_kinds(running.iter().map(activity_kind).chain(asking));
        let agents = running.len() + held.len();
        let Some(&(top, _)) = kinds.first() else {
            return div().into_any_element();
        };
        let input = kinds
            .iter()
            .find(|(kind, _)| *kind == ActivityKind::Input)
            .map_or(0, |(_, count)| *count);
        let count = |n: usize| [("count", Arg::Count(i64::try_from(n).unwrap_or(i64::MAX)))];
        let mut parts = vec![t(cx, common::RUNNING_WORK_AGENTS_LABEL, &count(agents))];
        if input > 0 {
            parts.push(t(cx, space::STATUS_BAR_AGENTS_INPUT_LABEL, &count(input)));
        }
        let locale = Clock::locale(cx);
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let summary = format::join_list(locale, &parts);
        let total = format::count(locale, i64::try_from(agents).unwrap_or(i64::MAX));
        let aria = t(
            cx,
            space::STATUS_BAR_AGENTS_ARIA,
            &[("summary", summary.into())],
        );
        let card = kinds.iter().fold(
            tooltip_card(t(cx, space::STATUS_BAR_AGENTS_TITLE, &[])),
            |card, (kind, n)| card.row(keyed(kind.label_key(), cx), n.to_string()),
        );
        let card = card.hint(t(cx, space::STATUS_BAR_AGENTS_OPEN_HINT, &[]));
        let target = most_urgent(&running, top).cloned();
        let (mode, window_key) = (self.mode.clone(), self.window_key.clone());
        let item = action_button("status-agents")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .icon("robot")
            .content(div().child(text(total)))
            .name(aria)
            .data("kind", top.name())
            .tooltip(card)
            .on_press(move |_, cx| {
                if let Some(session) = &target {
                    open(session, &mode, window_key.clone(), cx);
                } else if let Some(task) = held.first() {
                    open_task(task.clone(), &mode, window_key.clone(), cx);
                }
            });
        let item = if input > 0 {
            item.tone(Tone::Warn)
        } else {
            item
        };
        item.into_any_element()
    }
}

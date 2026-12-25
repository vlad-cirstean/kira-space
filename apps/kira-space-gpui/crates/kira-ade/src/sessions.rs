//! The Sessions tab: the strip of running sessions and the picked one's terminal.

use kira_ui::scale::{Dot, Space, Width};
use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, AsyncApp, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window, WindowId, div,
    prelude::FluentBuilder as _,
};
use kira_ade_state::activity::{ActivityKind, activity_kind, short_id};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::hosts::offline_banner;
use kira_core::stores::Shared;
use kira_core::terminals::mobile::{MobileTerminals, reclaim};
use kira_core::terminals::registry::{Status, TerminalSession};
use kira_core::terminals::store::TerminalStore;
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_core::view::toasts::toast_error;
use kira_i18n::Arg;
use kira_i18n::collate::natural_cmp;
use kira_i18n::format::clock_time;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, error::error_text};
use kira_terminal::TerminalView;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{
    CloseSessionArgs, FocusSessionArgs, MarkSessionSeenArgs, RestartSessionArgs, Session,
};
use kira_wire::bridge;

use crate::activity::relative;
use crate::ops::{OpKind, chip};
use crate::plan::{PlanView, open_agent_terminal};
use crate::sessions_menu::Menu;
use crate::text::keyed;

/// How long a finished session is on screen before it counts as viewed.
const SEEN_DWELL: Duration = Duration::from_millis(500);
/// The size a claimed terminal replays at until its view fits it.
const CLAIM_SIZE: (i64, i64) = (100, 30);

#[derive(Default)]
pub(crate) struct Sessions {
    /// The session each task was left on.
    picked: HashMap<String, String>,
    /// The terminal shown, by its id.
    view: Option<(String, Entity<TerminalView>)>,
    /// The terminal last claimed for the pane.
    claimed: String,
    /// The task whose terminal takes the keyboard once shown.
    focus_wanted: Option<String>,
    showing: AsyncAction,
    /// The session whose terminal no window holds, after a Show.
    missing: String,
    pub(crate) menu: Menu,
    /// A session asked for from outside, to check in the list when it is stopped.
    reveal: Option<(String, String)>,
    /// What a take over refused, by task.
    errors: HashMap<String, String>,
    /// The session counting towards being viewed.
    seen: Option<(String, Task<()>)>,
}

impl Sessions {
    pub(crate) fn pick(&mut self, task_id: &str, session_id: &str) {
        self.picked
            .insert(task_id.to_string(), session_id.to_string());
    }

    pub(crate) fn reveal(&mut self, task_id: &str, session_id: &str) {
        self.reveal = Some((task_id.to_string(), session_id.to_string()));
    }

    pub(crate) fn clear_error(&mut self, task_id: &str) {
        self.errors.remove(task_id);
    }

    pub(crate) fn set_error(&mut self, task_id: String, message: String) {
        self.errors.insert(task_id, message);
    }

    pub(crate) fn request_focus(&mut self, task_id: &str) {
        self.focus_wanted = Some(task_id.to_string());
    }

    pub(crate) fn action_error(&self, task_id: &str) -> Option<&String> {
        self.errors.get(task_id)
    }
}

/// Newest activity first.
pub(crate) fn by_recent(sessions: &mut [Session]) {
    sessions.sort_by(|a, b| {
        b.last_active_at
            .cmp(&a.last_active_at)
            .then_with(|| natural_cmp(&a.id, &b.id))
    });
}

pub(crate) fn activity_icon(kind: ActivityKind) -> impl IntoElement {
    let dot = |colour: gpui::Hsla| div().size(Dot::Md.px()).rounded_full().bg(colour);
    let letter_dot = |letter: &'static str| {
        div()
            .size(Dot::Lg.px())
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_scale(TextSize::Xs)
            .child(text(letter))
    };
    let drawn = match kind {
        ActivityKind::Input => letter_dot("!")
            .bg(colours::WARN.hsla())
            .text_color(colours::BG_CHROME.hsla()),
        ActivityKind::Working => dot(colours::OK.hsla()),
        ActivityKind::Unseen => dot(colours::INFO.hsla())
            .framed()
            .border_color(colours::INFO.hsla()),
        ActivityKind::Waiting => letter_dot("z")
            .framed_thick()
            .border_color(colours::INFO.hsla())
            .text_color(colours::INFO.hsla()),
        ActivityKind::Idle => div()
            .size(Dot::Md.px())
            .rounded_full()
            .framed_thick()
            .border_color(colours::FG_SUBTLE.hsla()),
        ActivityKind::Stopped => div().size(Dot::Sm.px()).bg(colours::FG_SUBTLE.hsla()),
    };
    mark("ade-activity", div().flex_none().child(drawn)).data("activity", kind.name())
}

impl PlanView {
    /// The task's sessions, running ones first by recency.
    fn running_sessions(&self, task_id: &str, cx: &App) -> Vec<Session> {
        let mut sessions = self.sessions(cx);
        sessions.retain(|s| s.task_id == task_id && s.state == "running");
        by_recent(&mut sessions);
        sessions
    }

    fn picked_session(&self, task_id: &str, running: &[Session]) -> Option<Session> {
        let picked = self.panel.sessions.picked.get(task_id);
        running
            .iter()
            .find(|s| Some(&s.id) == picked)
            .or_else(|| running.first())
            .cloned()
    }

    /// Claims the picked session's terminal when no window holds it, and keeps its view.
    pub(crate) fn ensure_sessions(
        &mut self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel.sessions.menu.ensure_trigger(cx);
        self.reveal_stopped(task_id, cx);
        let running = self.running_sessions(task_id, cx);
        let current = self.picked_session(task_id, &running);
        let Some(current) = current.filter(|s| !s.terminal_id.is_empty()) else {
            self.panel.sessions.view = None;
            self.panel.sessions.seen = None;
            return;
        };
        let store = TerminalStore::shared(cx);
        let terminal = current.terminal_id.clone();
        if store.read(cx).session(&terminal).is_none() && self.panel.sessions.claimed != terminal {
            self.panel.sessions.claimed.clone_from(&terminal);
            let window_key = self.window_key.clone();
            let entry = TerminalSession {
                tab_id: terminal.clone(),
                code_repo_id: String::new(),
                cwd: current.cwd.clone(),
                command: String::new(),
                status: Status::Running,
                exit_code: None,
                error: None,
                shell: String::new(),
            };
            store.update(cx, |store, cx| {
                store.adopt(entry, CLAIM_SIZE, "", &window_key, true, cx);
            });
        }
        let held = store.read(cx).session(&terminal).is_some();
        if !held {
            self.panel.sessions.view = None;
        } else if self
            .panel
            .sessions
            .view
            .as_ref()
            .is_none_or(|(id, _)| *id != terminal)
        {
            let view = TerminalView::new(terminal.clone(), cx);
            view.update(cx, |view, _| view.without_autofocus());
            self.panel.sessions.view = Some((terminal.clone(), view));
        }
        let phone_held = Shared::<MobileTerminals>::try_get(cx)
            .is_some_and(|phones| phones.read(cx).hold_of(&terminal, cx).is_some());
        if self.panel.sessions.focus_wanted.as_deref() == Some(task_id) {
            self.panel.sessions.focus_wanted = None;
            if let Some((_, view)) = self.panel.sessions.view.as_ref().filter(|_| !phone_held) {
                let focus = view.read(cx).focus_handle().clone();
                window.focus(&focus, cx);
            }
        }
        self.mark_seen(&current, held && window.is_window_active(), cx);
    }

    /// A stopped session asked for from outside is checked in the list.
    fn reveal_stopped(&mut self, task_id: &str, cx: &App) {
        let Some((task, id)) = self.panel.sessions.reveal.clone() else {
            return;
        };
        let session = self.sessions(cx).into_iter().find(|s| s.id == id);
        let Some(session) = session.filter(|_| task == task_id) else {
            return;
        };
        self.panel.sessions.reveal = None;
        if session.state != "running" {
            self.open_sessions_menu(task_id, Some(id));
        }
    }

    fn mark_seen(&mut self, session: &Session, present: bool, cx: &mut Context<Self>) {
        if !session.unseen || !present {
            self.panel.sessions.seen = None;
            return;
        }
        let seen = &self.panel.sessions.seen;
        if seen.as_ref().is_some_and(|(id, _)| *id == session.id) {
            return;
        }
        let args = MarkSessionSeenArgs {
            session_id: session.id.clone(),
        };
        let task = cx.spawn(async move |_, cx| {
            cx.background_executor().timer(SEEN_DWELL).await;
            cx.update(|cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_MARK_SESSION_SEEN, (args,), cx);
                kira_core::log::fire(call, "ade", "cannot mark the session seen", cx);
            });
        });
        self.panel.sessions.seen = Some((session.id.clone(), task));
    }

    /// Strip tab name: the agent, then the repo or the task-level scope.
    pub(crate) fn tab_name(&self, session: &Session, cx: &Context<Self>) -> String {
        let repo = self
            .board(cx)
            .and_then(|board| {
                board
                    .branches
                    .iter()
                    .find(|b| b.id == session.branch_id)
                    .map(|b| b.code_repo_id.clone())
            })
            .map(|code_repo_id| self.repo_name(&code_repo_id, cx));
        let first = format!("{} {}", self.agent_label(cx), short_id(&session.id));
        let scope = repo.unwrap_or_else(|| t(cx, space::ADE_NEEDS_SCOPE_SPEC_LABEL, &[]));
        let name = format!("{first} · {scope}");
        if session.resumes.is_empty() {
            name
        } else {
            t(
                cx,
                space::ADE_SESSION_LIST_RESUMED_LABEL,
                &[("name", Arg::Text(name))],
            )
        }
    }

    fn strip(
        &self,
        task_id: &str,
        running: &[Session],
        current: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let phones: Vec<String> =
            Shared::<MobileTerminals>::try_get(cx).map_or_else(Vec::new, |p| {
                let holds = p.read(cx).holds(cx);
                holds.iter().map(|h| h.terminal_id.clone()).collect()
            });
        let mut row = div()
            .id("ade-session-strip-scroll")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_by(Space::S2)
            .pad_x(Space::S2)
            .pad_y(Space::S2)
            .overflow_x_scroll();
        for session in running {
            let kind = activity_kind(session);
            let selected = session.id == current;
            let activity = keyed(kind.label_key(), cx);
            let tip = t(
                cx,
                space::ADE_TUI_STATUS_LABEL,
                &[
                    ("activity", Arg::Text(activity)),
                    ("ago", Arg::Text(relative(session.last_active_at, cx))),
                ],
            );
            let view = cx.weak_entity();
            let (task, id) = (task_id.to_string(), session.id.clone());
            let name = self.tab_name(session, cx);
            let mut tab = action_button(SharedString::from(format!(
                "ade-session-tab-{}",
                session.id
            )))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .pressed(selected)
            .name(name.clone())
            .data("mode", session.mode.clone())
            .data("class", "font-data")
            .tooltip(tooltip_card(tip).testid("ade-session-tip"))
            .content(
                div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S2)
                    .child(activity_icon(kind))
                    .child(div().truncate().child(text(name)))
                    .children(phones.contains(&session.terminal_id).then(|| {
                        mark(
                            "ade-session-phone",
                            div().flex_none().child(icon("device-mobile")),
                        )
                    }))
                    .children(
                        [OpKind::RestartSession, OpKind::CloseSession]
                            .into_iter()
                            .find(|op| self.running(*op, &session.id))
                            .map(|op| chip(op, cx)),
                    ),
            )
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.panel.sessions.pick(&task, &id);
                    this.panel.sessions.request_focus(&task);
                    cx.notify();
                })
                .ok();
            });
            if selected {
                tab = tab.data("selected", "true");
            }
            let view = cx.weak_entity();
            let id = session.id.clone();
            row = row.child(
                div()
                    .flex_none()
                    .max_wide(Width::W55)
                    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        cx.stop_propagation();
                        session_menu(&view, &id, event.position, window, cx);
                    })
                    .child(tab),
            );
        }
        mark(
            "ade-session-strip",
            div().flex().flex_1().min_w_0().child(row),
        )
    }

    pub(crate) fn sessions_tab(
        &self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let running = self.running_sessions(task_id, cx);
        let current = self.picked_session(task_id, &running);
        let mut tab = div().flex().flex_col().flex_1().min_h_0();
        if self.archived_task(task_id, cx).is_some() {
            return mark(
                "ade-sessions-tab",
                tab.child(self.archived_sessions(task_id, current, cx)),
            );
        }
        let id = current.as_ref().map_or("", |s| s.id.as_str());
        let menu = self.sessions_menu_trigger(task_id, id, window, cx);
        let strip = menu
            .is_some()
            .then(|| self.strip(task_id, &running, id, cx));
        let launch = self.launch_button(task_id, cx);
        tab = tab.child(mark(
            "ade-session-bar-row",
            div()
                .flex()
                .items_center()
                .pr(Space::S3.px())
                .bg(colours::BG_CHROME.hsla())
                .children(strip)
                .children(menu)
                .child(div().ml_auto().flex_none().child(launch)),
        ));
        match current {
            Some(session) => tab = tab.child(self.tui_pane(&session, cx)),
            None => {
                let label = t(cx, space::ADE_SESSION_LIST_EMPTY_EMPTY, &[]);
                tab = tab.child(mark(
                    "ade-sessions-empty",
                    div().flex_1().pad(Space::S5).child(empty_state(label)),
                ));
            }
        }
        mark("ade-sessions-tab", tab)
    }

    /// An archived task starts nothing: a live session's terminal, else the list to resume from.
    fn archived_sessions(
        &self,
        task_id: &str,
        current: Option<Session>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(session) = current {
            return self.tui_pane(&session, cx).into_any_element();
        }
        let mut stopped = self.sessions(cx);
        stopped.retain(|s| s.task_id == task_id);
        by_recent(&mut stopped);
        if stopped.is_empty() {
            let label = t(cx, space::ADE_SESSION_LIST_EMPTY_EMPTY, &[]);
            return mark(
                "ade-sessions-empty",
                div().flex_1().pad(Space::S5).child(empty_state(label)),
            )
            .into_any_element();
        }
        self.inline_sessions(task_id, &stopped, cx)
    }

    fn tui_pane(&self, session: &Session, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let held = self
            .panel
            .sessions
            .view
            .as_ref()
            .filter(|(id, _)| *id == session.terminal_id);
        let body = match held {
            Some((_, view)) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(view.clone())
                .into_any_element(),
            None => self.elsewhere(session, cx),
        };
        let host_id = self
            .board(cx)
            .and_then(|board| {
                board
                    .tasks
                    .iter()
                    .find(|t| t.id == session.task_id)
                    .map(|t| t.host_id.clone())
            })
            .unwrap_or_default();
        let banner = offline_banner(&host_id, cx);
        let link_down = banner.is_some();
        if let Some((_, view)) = held {
            view.update(cx, |view, _| view.set_readonly(link_down));
        }
        let overlay = held
            .is_some()
            .then(|| self.phone_overlay(&session.terminal_id, cx))
            .flatten();
        mark(
            "ade-tui-pane",
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .children(banner)
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .child(terminal_pane(body, link_down))
                        .children(overlay),
                ),
        )
    }

    /// Covers a terminal a phone controls; Reconnect takes it back.
    fn phone_overlay(&self, terminal_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let phones = Shared::<MobileTerminals>::try_get(cx)?;
        let hold = phones.read(cx).hold_of(terminal_id, cx)?.clone();
        let device = [("device", Arg::Text(hold.label.clone()))];
        let mut column = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_by(Space::S4)
            .pad(Space::S5)
            .bg(colours::BG.hsla())
            .child(text(t(cx, space::ADE_TUI_CONTROLLED_LABEL, &device)));
        if !hold.connected {
            let at = clock_time(hold.returns_at, &Clock::zone(cx)).unwrap_or_default();
            let time = [("time", Arg::Text(at.chars().take(5).collect()))];
            let line = t(cx, space::ADE_TUI_OFFLINE_STATUS, &time);
            column = column.child(mark(
                "ade-tui-phone-offline",
                div().text_color(colours::FG_MUTED.hsla()).child(text(line)),
            ));
        }
        let view = self.panel.sessions.view.as_ref().map(|(_, v)| v.clone());
        let terminal = terminal_id.to_string();
        column = column.child(
            action_button("ade-tui-reconnect")
                .label(t(cx, space::ADE_TUI_RECONNECT_LABEL, &[]))
                .variant(ButtonVariant::Dialog)
                .size(ButtonSize::Kira)
                .on_press(move |_, cx| {
                    let size = view
                        .as_ref()
                        .and_then(|v| v.read(cx).grid())
                        .map(|(cols, rows)| (cols as i64, rows as i64));
                    reclaim(&terminal, size, cx);
                }),
        );
        let cover = div()
            .id("ade-tui-phone-cover")
            .absolute()
            .inset_0()
            .occlude();
        Some(
            cover
                .child(mark("ade-tui-phone-overlay", column))
                .into_any_element(),
        )
    }

    /// Another window holds the terminal: Show raises it.
    fn elsewhere(&self, session: &Session, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.weak_entity();
        let (id, task_id) = (session.id.clone(), session.task_id.clone());
        let show = action_button("ade-tui-show")
            .label(t(cx, common::ACTION_SHOW_LABEL, &[]))
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::Kira)
            .pending(self.panel.sessions.showing.pending())
            .on_press(move |window, cx| {
                let window = window.window_handle().window_id();
                view.update(cx, |this, cx| {
                    this.show_session(task_id.clone(), id.clone(), window, cx);
                })
                .ok();
            });
        let mut column = div()
            .flex()
            .flex_col()
            .items_start()
            .gap_by(Space::S4)
            .pad(Space::S5)
            .child(show);
        if self.panel.sessions.missing == session.id {
            let hint = t(cx, space::ADE_TUI_MISSING_HINT, &[]);
            column = column.child(mark(
                "ade-tui-missing",
                div().text_color(colours::FG_MUTED.hsla()).child(text(hint)),
            ));
        }
        mark("ade-tui-elsewhere", column).into_any_element()
    }

    fn show_session(
        &mut self,
        task_id: String,
        session_id: String,
        window: gpui::WindowId,
        cx: &mut Context<Self>,
    ) {
        self.panel.sessions.missing.clear();
        let args = FocusSessionArgs {
            session_id: session_id.clone(),
            task_id: task_id.clone(),
        };
        self.panel.sessions.showing.run(
            cx,
            |this: &mut Self| &mut this.panel.sessions.showing,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_FOCUS_SESSION, (args,), cx);
                async move { Ok(call.await.map_err(|error| error_text(&error))) }
            },
            move |shown, this, cx| {
                match shown {
                    Ok(true) => this.panel.sessions.pick(&task_id, &session_id),
                    // The holder is gone: the agent may wait unowned, so claim again.
                    Ok(false) => {
                        this.panel.sessions.claimed.clear();
                        this.panel.sessions.missing = session_id;
                    }
                    Err(message) => toast_error(window, message, cx),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Runs `call` as the session's op; a restart opens the terminal it launches.
    fn restart_session(&mut self, session: &Session, window: WindowId, cx: &mut Context<Self>) {
        let (id, task_id) = (session.id.clone(), session.task_id.clone());
        let args = RestartSessionArgs {
            session_id: id.clone(),
        };
        let owner = task_id.clone();
        self.panel.sessions.clear_error(&task_id);
        self.run_op(
            OpKind::RestartSession,
            owner,
            &id,
            window,
            move |cx| {
                let this = cx.weak_entity();
                let mut app = cx.to_async();
                let call = client::call(bridge::ADE_TASK_SERVICE_RESTART_SESSION, (args,), cx);
                async move {
                    let launched = call.await.map_err(|error| error_text(&error));
                    let launch = refused(launched, &this, &task_id, &mut app)?;
                    this.update(&mut app, |this, cx| {
                        if !launch.terminal_id.is_empty() {
                            open_agent_terminal(&launch, &this.window_key, cx);
                        }
                        if !launch.session_id.is_empty() {
                            this.panel.sessions.pick(&task_id, &launch.session_id);
                        }
                    })
                    .ok();
                    Ok(())
                }
            },
            cx,
        );
    }

    fn close_session(&mut self, session: &Session, window: WindowId, cx: &mut Context<Self>) {
        let args = CloseSessionArgs {
            session_id: session.id.clone(),
        };
        let task_id = session.task_id.clone();
        self.panel.sessions.clear_error(&task_id);
        self.run_op(
            OpKind::CloseSession,
            session.task_id.clone(),
            &session.id,
            window,
            move |cx| {
                let this = cx.weak_entity();
                let mut app = cx.to_async();
                let call = client::call(bridge::ADE_TASK_SERVICE_CLOSE_SESSION, (args,), cx);
                async move {
                    let closed = call.await.map(drop).map_err(|error| error_text(&error));
                    refused(closed, &this, &task_id, &mut app)
                }
            },
            cx,
        );
    }

    fn take_over_session(&mut self, session: &Session, window: WindowId, cx: &mut Context<Self>) {
        let (task_id, id) = (session.task_id.clone(), session.id.clone());
        self.take_over(task_id, id, window, cx);
    }

    pub(crate) fn session_items(
        &self,
        view: &WeakEntity<PlanView>,
        session: &Session,
        window: &Window,
        cx: &App,
    ) -> Vec<MenuItem> {
        let id = &session.id;
        let window = window.window_handle().window_id();
        let act = |name: &str, label: String, glyph: &'static str, disabled: bool, run: Act| {
            let mut entry = Entry::new(format!("ade-session-{name}"), label, glyph);
            entry.disabled = disabled;
            let (view, session) = (view.clone(), session.clone());
            MenuItem::item(entry, move |cx| {
                view.update(cx, |this, cx| run(this, &session, window, cx))
                    .ok();
            })
        };
        let archived = self.archived_task(&session.task_id, cx).is_some();
        let mut items = if archived && session.state != "running" {
            let resume = act(
                "resume-menu",
                t(cx, common::ACTION_RESUME_LABEL, &[]),
                "debug-continue",
                self.panel.sessions.menu.taking(id),
                PlanView::take_over_session,
            );
            (!session.agent_session_id.is_empty())
                .then_some(resume)
                .into_iter()
                .collect()
        } else if session.state == "running" {
            vec![
                act(
                    "restart",
                    t(cx, space::ADE_SESSION_TAB_RESTART_LABEL, &[]),
                    "debug-restart",
                    self.running(OpKind::RestartSession, id),
                    PlanView::restart_session,
                ),
                act(
                    "close",
                    t(cx, space::ADE_SESSION_TAB_CLOSE_LABEL, &[]),
                    "close",
                    self.running(OpKind::CloseSession, id),
                    PlanView::close_session,
                ),
            ]
        } else {
            vec![act(
                "takeover-menu",
                t(cx, common::ACTION_TAKE_OVER_LABEL, &[]),
                "debug-continue",
                self.panel.sessions.menu.taking(id),
                PlanView::take_over_session,
            )]
        };
        let mut copy = Entry::new(
            "ade-session-copy-id",
            t(cx, space::ADE_SESSION_TAB_COPY_ID_LABEL, &[]),
            "copy",
        );
        let agent_id = session.agent_session_id.clone();
        if agent_id.is_empty() {
            copy.disabled = true;
            copy.hint = Some(t(cx, space::ADE_SESSION_LIST_WAITING_ID_STATUS, &[]).into());
        }
        items.push(MenuItem::Separator);
        items.push(MenuItem::item(copy, move |cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(agent_id.clone()));
        }));
        items
    }
}

/// Keeps what a session op refused on the task's panel too.
pub(crate) fn refused<T>(
    result: Result<T, String>,
    view: &WeakEntity<PlanView>,
    task_id: &str,
    cx: &mut AsyncApp,
) -> Result<T, String> {
    if let Err(message) = &result {
        view.update(cx, |this, _| {
            this.panel
                .sessions
                .set_error(task_id.to_string(), message.clone());
        })
        .ok();
    }
    result
}

type Act = fn(&mut PlanView, &Session, WindowId, &mut Context<PlanView>);

pub(crate) fn session_menu(
    view: &WeakEntity<PlanView>,
    session_id: &str,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let items = view.update(cx, |this, cx| {
        let session = this.sessions(cx).into_iter().find(|s| s.id == session_id)?;
        this.close_sessions_menu(cx);
        Some(this.session_items(view, &session, window, cx))
    });
    if let Ok(Some(items)) = items {
        open_menu(window, at, items, cx);
    }
}

/// The terminal, inert and marked so while its host's link is down: nothing reaches it.
fn terminal_pane(body: AnyElement, link_down: bool) -> AnyElement {
    let pane = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(body)
        .when(link_down, |el| {
            el.child(div().absolute().top_0().left_0().size_full().occlude())
        });
    let marked = mark("ade-tui-terminal", pane).flag("readonly", link_down);
    if link_down {
        marked.data("inert", "").into_any_element()
    } else {
        marked.into_any_element()
    }
}

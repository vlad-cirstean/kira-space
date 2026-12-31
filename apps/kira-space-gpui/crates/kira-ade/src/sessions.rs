//! A task's sessions: the strip of running ones and the picked one's terminal.

use kira_ui::column;
use kira_ui::controls::colour_dot;
use kira_ui::controls::{DotShape, Tone, shaped_dot};
use kira_ui::controls::{clipped, data_of, muted};
use kira_ui::controls::{filled_mark, ring_mark, sized};
use kira_ui::scale::{Dot, SESSION_BAR_COMPACT_W, Space, Width};
use kira_ui::{Ground, pane_root};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AsyncApp, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window, WindowId, div,
    prelude::FluentBuilder as _, px,
};
use kira_ade_state::activity::{ActivityKind, activity_kind};
use kira_ade_state::sessions::{SessionName, SessionTitle, session_title};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::hosts::offline_banner;
use kira_core::stores::Shared;
use kira_core::terminals::mobile::{MobileTerminals, reclaim};
use kira_core::terminals::store::TerminalStore;
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_core::view::toasts::toast_error;
use kira_i18n::Arg;
use kira_i18n::collate::natural_cmp;
use kira_i18n::format::clock_time;
use kira_i18n::messages::catalog::{common, docker, git, space};
use kira_query::{client, error::error_text};
use kira_terminal::TerminalView;
use kira_ui::controls::{
    ButtonSize, ButtonVariant, MenuAt, RowMenu as _, action_button, empty_state, focus_for,
};
use kira_ui::overlay::tooltip::{TooltipCard, tooltip_card};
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
    /// The task whose list of stopped sessions takes the keyboard as it is drawn.
    focus_list: Option<String>,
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
    strip_scroll: ScrollHandle,
    /// The tab and bar width the strip last scrolled into view for.
    strip_shown: RefCell<(String, Pixels)>,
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

/// A title as words: the name, and its number when a running twin came first.
pub(crate) fn title_words(title: SessionTitle<'_>, cx: &App) -> String {
    let name = match title.name {
        SessionName::Orchestrator => t(cx, space::ADE_ORCHESTRATOR_BADGE_LABEL, &[]),
        SessionName::Named(name) => name.to_string(),
    };
    match title.nth {
        Some(nth) => format!("{name} {nth}"),
        None => name,
    }
}

pub(crate) fn activity_icon(kind: ActivityKind) -> impl IntoElement {
    let dot = |colour| colour_dot(f32::from(Dot::Md.px()), Some(colour));
    let letter = |letter: &str| sized(TextSize::Xs, letter.to_owned());
    let drawn = match kind {
        ActivityKind::Input => filled_mark(Dot::Lg.px(), colours::WARN)
            .child(letter("!"))
            .into_any_element(),
        ActivityKind::Working => dot(colours::OK).into_any_element(),
        ActivityKind::Unseen => dot(colours::INFO).into_any_element(),
        ActivityKind::Waiting => ring_mark(Dot::Lg.px(), colours::INFO, true)
            .child(letter("z"))
            .into_any_element(),
        ActivityKind::Idle => ring_mark(Dot::Md.px(), colours::FG_SUBTLE, true).into_any_element(),
        ActivityKind::Stopped => {
            shaped_dot(Tone::Muted, DotShape::Square, false, None).into_any_element()
        }
    };
    mark("ade-activity", div().flex_none().child(drawn)).data("activity", kind.name())
}

/// The codicon of the agent that runs a session. Codicons has no `OpenCode` mark.
pub(crate) fn agent_glyph(provider: &str) -> &'static str {
    match provider {
        "claude" => "claude",
        _ => "robot",
    }
}

impl PlanView {
    /// The task's sessions, running ones first by recency.
    pub(crate) fn running_sessions(&self, task_id: &str, cx: &App) -> Vec<Session> {
        let mut sessions = self.sessions(cx);
        sessions.retain(|s| s.task_id == task_id && s.state == "running");
        by_recent(&mut sessions);
        sessions
    }

    pub(crate) fn picked_session(&self, task_id: &str, running: &[Session]) -> Option<Session> {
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
        shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel.sessions.menu.ensure_trigger(cx);
        self.reveal_stopped(task_id, cx);
        let running = self.running_sessions(task_id, cx);
        let current = self.picked_session(task_id, &running);
        self.wants_list(task_id, current.is_none(), cx);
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
            store.update(cx, |store, cx| {
                store.claim(&terminal, &current.cwd, CLAIM_SIZE, &window_key, cx);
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
        if shown && self.panel.sessions.focus_wanted.as_deref() == Some(task_id) {
            self.panel.sessions.focus_wanted = None;
            if let Some((_, view)) = self.panel.sessions.view.as_ref().filter(|_| !phone_held) {
                let focus = view.read(cx).focus_handle().clone();
                window.focus(&focus, cx);
            }
        }
        let present = shown && held && window.is_window_active() && window.is_visible();
        self.mark_seen(&current, present, cx);
    }

    /// An act on a task with stopped sessions only hands the keyboard to their list. A pick the
    /// list of sessions does not hold yet is a launch, whose terminal takes it.
    fn wants_list(&mut self, task_id: &str, none_running: bool, cx: &App) {
        self.panel.sessions.focus_list = None;
        if !none_running || self.panel.sessions.focus_wanted.as_deref() != Some(task_id) {
            return;
        }
        let mut own = self.sessions(cx);
        own.retain(|s| s.task_id == task_id);
        let picked = self.panel.sessions.picked.get(task_id);
        if own.is_empty() || picked.is_some_and(|id| !own.iter().any(|s| s.id == *id)) {
            return;
        }
        self.panel.sessions.focus_wanted = None;
        self.panel.sessions.focus_list = Some(task_id.to_string());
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

    /// The session's short name among `all`: its spawn name or the orchestrator's.
    pub(crate) fn tab_name(
        &self,
        session: &Session,
        all: &[Session],
        cx: &Context<Self>,
    ) -> String {
        title_words(session_title(session, all), cx)
    }

    /// The product name of the agent a provider id stands for.
    pub(crate) fn agent_product(&self, provider: &str, cx: &App) -> String {
        self.providers(cx)
            .into_iter()
            .find(|(id, _)| id == provider)
            .map_or_else(|| self.product_label(cx), |(_, product)| product)
    }

    fn tab_card(&self, session: &Session, name: String, cx: &Context<Self>) -> TooltipCard {
        let activity = keyed(activity_kind(session).label_key(), cx);
        let state = t(
            cx,
            common::COMMA_PAIR_LABEL,
            &[
                ("first", Arg::Text(activity)),
                ("second", Arg::Text(relative(session.last_active_at, cx))),
            ],
        );
        let mut card = tooltip_card(name)
            .titled()
            .row(
                t(cx, common::ORIGIN_AGENT_LABEL, &[]),
                self.agent_product(&session.provider, cx),
            )
            .row(t(cx, git::CHANGE_REQUEST_STATE_LABEL, &[]), state);
        let branch = self.board(cx).and_then(|board| {
            board
                .branches
                .iter()
                .find(|b| b.id == session.branch_id)
                .map(|b| (b.code_repo_id.clone(), b.name.clone()))
        });
        if let Some((code_repo_id, branch)) = branch {
            let place = t(
                cx,
                common::DOT_PAIR_LABEL,
                &[
                    ("first", Arg::Text(self.repo_name(&code_repo_id, cx))),
                    ("second", Arg::Text(branch)),
                ],
            );
            card = card.row(t(cx, common::FIELD_BRANCH_LABEL, &[]), place);
        }
        if !session.resumes.is_empty() {
            card = card.row(
                t(cx, space::ADE_SESSION_LIST_TIP_RESUMED_LABEL, &[]),
                t(cx, docker::RESOURCE_YES_OPTION, &[]),
            );
        }
        card.testid("ade-session-tip")
    }

    fn strip(
        &self,
        task_id: &str,
        running: &[Session],
        current: &str,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let compact = width < px(SESSION_BAR_COMPACT_W);
        // A new pick or a resized bar brings the picked tab back into view.
        let scroll = &self.panel.sessions.strip_scroll;
        let shown = (current.to_string(), width);
        if *self.panel.sessions.strip_shown.borrow() != shown
            && let Some(at) = running.iter().position(|s| s.id == current)
        {
            scroll.scroll_to_item(at);
            *self.panel.sessions.strip_shown.borrow_mut() = shown;
        }
        let phones: Vec<String> =
            Shared::<MobileTerminals>::try_get(cx).map_or_else(Vec::new, |p| {
                let holds = p.read(cx).holds(cx);
                holds.iter().map(|h| h.terminal_id.clone()).collect()
            });
        let mut row = kira_ui::row(Space::S1)
            .id("ade-session-strip-scroll")
            .flex_1()
            .min_w_0()
            .pad_x(Space::S3)
            .pad_y(Space::S2)
            .overflow_x_scroll()
            .track_scroll(scroll);
        for session in running {
            let kind = activity_kind(session);
            let selected = session.id == current;
            let view = cx.weak_entity();
            let (task, id) = (task_id.to_string(), session.id.clone());
            let name = self.tab_name(session, running, cx);
            let title = session_title(session, running);
            let base = title_words(SessionTitle { nth: None, ..title }, cx);
            let testid = SharedString::from(format!("ade-session-tab-{}", session.id));
            let focus = focus_for(&testid, window, cx);
            // A narrow bar clips the tabs not picked sooner.
            let widest = if compact && !selected {
                Width::W24
            } else {
                Width::W40
            };
            let mut tab =
                action_button(testid.clone())
                    .focus_handle(&focus)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::KiraSnug)
                    .pressed(selected)
                    .name(name.clone())
                    .data("mode", session.mode.clone())
                    .data("class", "font-data")
                    .tooltip(self.tab_card(session, name.clone(), cx))
                    .content(
                        kira_ui::row(Space::S2)
                            .max_wide(widest)
                            .child(activity_icon(kind))
                            .child(mark(
                                "ade-session-agent",
                                div()
                                    .flex_none()
                                    .child(icon(agent_glyph(&session.provider))),
                            ))
                            // The number stays whole; only the name is cut.
                            .child(data_of(
                                div().flex().min_w_0().child(clipped(base)).children(
                                    title.nth.map(|nth| {
                                        mark(
                                            "ade-session-nth",
                                            div().flex_none().child(text(format!(" {nth}"))),
                                        )
                                    }),
                                ),
                            ))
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
                            this.panel.show_session(&task, &id, cx);
                            cx.notify();
                        })
                        .ok();
                    });
            if selected {
                tab = tab.data("selected", "true");
            }
            let view = cx.weak_entity();
            let id = session.id.clone();
            let menu: MenuAt = Rc::new(move |at, window, cx| {
                session_menu(&view, &id, at, window, cx);
            });
            row = row.child(
                div()
                    .id(SharedString::from(format!("{testid}-menu")))
                    .flex_none()
                    .row_menu(&focus, menu)
                    .child(tab),
            );
        }
        mark(
            "ade-session-strip",
            div().flex().flex_1().min_w_0().child(row),
        )
    }

    /// The task pane's body: the session bar over the terminal, the stopped ones, or the offer
    /// to start.
    pub(crate) fn sessions_tab(
        &self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let running = self.running_sessions(task_id, cx);
        let current = self.picked_session(task_id, &running);
        let mut tab = kira_ui::column(Space::S0).flex_1().min_h_0();
        if self.archived_task(task_id, cx).is_some() {
            return mark(
                "ade-sessions-tab",
                tab.child(self.archived_sessions(task_id, current, cx)),
            );
        }
        let id = current.as_ref().map_or("", |s| s.id.as_str());
        let width = px(self.sessions_width(task_id, window, cx));
        let strip =
            (!running.is_empty()).then(|| self.strip(task_id, &running, id, width, window, cx));
        let menu = self.sessions_menu_trigger(task_id, id, window, cx);
        tab = tab.child(mark(
            "ade-session-bar-row",
            kira_ui::row(Space::S2)
                .pr(Space::S3.px())
                .pad_y(Space::S1)
                .children(strip)
                .child(div().ml_auto().flex_none().child(menu)),
        ));
        match current {
            Some(session) => tab = tab.child(self.tui_pane(&session, cx)),
            None => {
                let stopped = self.stopped_sessions(task_id, cx);
                if stopped.is_empty() {
                    tab = tab.child(self.no_sessions(task_id, true, cx));
                } else {
                    let focus = self.panel.sessions.focus_list.as_deref() == Some(task_id);
                    tab = tab.child(self.inline_sessions(task_id, &stopped, focus, cx));
                }
            }
        }
        mark("ade-sessions-tab", tab)
    }

    /// Every session of a task that runs none, newest first.
    fn stopped_sessions(&self, task_id: &str, cx: &App) -> Vec<Session> {
        let mut stopped = self.sessions(cx);
        stopped.retain(|s| s.task_id == task_id);
        by_recent(&mut stopped);
        stopped
    }

    /// The empty body; a task still on the board offers the launch menu.
    fn no_sessions(&self, task_id: &str, startable: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut state = empty_state(t(cx, space::ADE_SESSION_LIST_NONE_YET_EMPTY, &[]))
            .icon("terminal")
            .fill(true);
        if startable {
            let usable = self.launch_usable(task_id, cx);
            let hint = if usable {
                space::ADE_SESSION_LIST_NONE_YET_HINT
            } else {
                space::ADE_TASK_LAUNCH_REASON_NO_WORKTREE_LABEL
            };
            let start = action_button("ade-sessions-empty-start")
                .icon("add")
                .label(t(cx, space::ADE_SESSION_LIST_START_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::Kira)
                .disabled(!usable)
                .data("haspopup", "menu")
                .on_press_at(self.launch_menu_press(task_id, cx));
            state = state.description(t(cx, hint, &[])).child(start);
        }
        mark(
            "ade-sessions-empty",
            kira_ui::column(Space::S0)
                .flex_1()
                .min_h_0()
                .pad(Space::S5)
                .child(state),
        )
        .into_any_element()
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
        let stopped = self.stopped_sessions(task_id, cx);
        if stopped.is_empty() {
            return self.no_sessions(task_id, false, cx);
        }
        self.inline_sessions(task_id, &stopped, true, cx)
    }

    fn tui_pane(&self, session: &Session, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let held = self
            .panel
            .sessions
            .view
            .as_ref()
            .filter(|(id, _)| *id == session.terminal_id);
        let body = match held {
            Some((_, view)) => kira_ui::column(Space::S0)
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
            kira_ui::column(Space::S0)
                .flex_1()
                .min_h_0()
                .children(banner)
                .child(
                    kira_ui::column(Space::S0)
                        .relative()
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
        let mut column = pane_root(Ground::Base)
            .gap_by(Space::S4)
            .items_center()
            .justify_center()
            .pad(Space::S5)
            .child(text(t(cx, space::ADE_TUI_CONTROLLED_LABEL, &device)));
        if !hold.connected {
            let at = clock_time(hold.returns_at, &Clock::zone(cx)).unwrap_or_default();
            let time = [("time", Arg::Text(at.chars().take(5).collect()))];
            let line = t(cx, space::ADE_TUI_OFFLINE_STATUS, &time);
            column = column.child(mark("ade-tui-phone-offline", muted(line)));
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
        let mut column = column(Space::S4).items_start().pad(Space::S5).child(show);
        if self.panel.sessions.missing == session.id {
            let hint = t(cx, space::ADE_TUI_MISSING_HINT, &[]);
            column = column.child(mark("ade-tui-missing", muted(hint)));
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
            let entry = Entry::new(format!("ade-session-{name}"), label, glyph).disabled(disabled);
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
            copy = copy
                .disabled(true)
                .hint(t(cx, space::ADE_SESSION_LIST_WAITING_ID_STATUS, &[]));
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
    let pane = kira_ui::column(Space::S0)
        .relative()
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

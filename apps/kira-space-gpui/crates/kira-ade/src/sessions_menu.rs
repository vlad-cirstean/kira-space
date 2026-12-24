//! The Sessions dropdown of a task: every session in scope, Running then Stopped, and Take over.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AsyncApp, Bounds, Context, ElementId, FocusHandle, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, SharedString, Styled as _, Task,
    WeakEntity, Window, div, point, prelude::FluentBuilder as _, px,
};
use kira_ade_state::activity::{ActivityKind, activity_kind, short_id};
use kira_core::behaviour::query::matches_query;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::CallError;
use kira_query::{client, error::error_text};
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::overlay::point_popover;
use kira_ui::picker::{Combobox, ComboboxLabels, PickerGroup, PickerOption, combobox};
use kira_ui::tokens::colours;
use kira_ui::{KiraStyle as _, TextSize, icon, mark, text};
use kira_wire::adewire::{Launch, Session, TakeOverArgs};
use kira_wire::bridge;

use crate::activity::{relative, tool_label};
use crate::archived::restore_call;
use crate::ops::OpKind;
use crate::plan::{PlanView, open_agent_terminal};
use crate::services::ensure_services;
use crate::sessions::{activity_icon, by_recent, session_menu};
use crate::text::keyed;

/// Rows from which the list offers a filter.
const FILTER_FROM: usize = 6;
const WIDTH: f32 = 480.0;
const MAX_HEIGHT: f32 = 480.0;
/// Between retries of a take over that waits for its worktree's prepare script.
const PREPARE_RETRY: Duration = Duration::from_secs(2);

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
pub(crate) struct Menu {
    open: Option<Open>,
    /// The trigger's place, as last drawn.
    at: Rc<Cell<Bounds<Pixels>>>,
    trigger: Option<FocusHandle>,
    /// The session whose take over is in flight; dropping it stops the wait.
    taking: Option<(String, Task<()>)>,
    /// The task and filter text of the list an archived task shows in its panel.
    inline: (String, String),
}

struct Open {
    task: String,
    query: String,
    /// The session the list opens on, checked.
    reveal: Option<String>,
}

impl Menu {
    pub(crate) fn ensure_trigger(&mut self, cx: &mut App) {
        self.trigger.get_or_insert_with(|| cx.focus_handle());
    }

    pub(crate) fn taking(&self, session_id: &str) -> bool {
        self.taking.as_ref().is_some_and(|(id, _)| id == session_id)
    }
}

/// One row's words, read before the list draws.
struct Row {
    session: Session,
    kind: ActivityKind,
    name: String,
    place: String,
    state: String,
    ago: String,
    hint: String,
    waiting: String,
    tool: String,
    pending: bool,
    chip: Option<OpKind>,
}

impl PlanView {
    fn task_sessions(&self, task_id: &str, cx: &App) -> Vec<Session> {
        let mut sessions = self.sessions(cx);
        sessions.retain(|s| s.task_id == task_id);
        by_recent(&mut sessions);
        sessions
    }

    pub(crate) fn open_sessions_menu(&mut self, task_id: &str, reveal: Option<String>) {
        self.panel.sessions.menu.open = Some(Open {
            task: task_id.to_string(),
            query: String::new(),
            reveal,
        });
    }

    pub(crate) fn close_sessions_menu(&mut self, cx: &mut Context<Self>) {
        self.panel.sessions.menu.open = None;
        cx.notify();
    }

    /// The button that opens the list; none without a session in scope.
    pub(crate) fn sessions_menu_trigger(
        &self,
        task_id: &str,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sessions = self.task_sessions(task_id, cx);
        if sessions.is_empty() {
            return None;
        }
        let attention = sessions.iter().any(|s| {
            s.state == "running" && s.id != current && activity_kind(s) == ActivityKind::Input
        });
        let focus = self.panel.sessions.menu.trigger.clone()?;
        let label = t(cx, space::COMMON_SESSIONS_LABEL, &[]);
        let count = sessions.len().to_string();
        let content = div()
            .flex()
            .items_center()
            .gap_1()
            .when(attention, |row| {
                row.child(mark(
                    "ade-sessions-menu-attention",
                    div().child(activity_icon(ActivityKind::Input)),
                ))
            })
            .child(text(label.clone()))
            .child(
                badge("ade-sessions-menu-count")
                    .variant(BadgeVariant::Count)
                    .label(count),
            )
            .child(icon("chevron-down"));
        let view = cx.weak_entity();
        let task = task_id.to_string();
        let trigger = action_button("ade-sessions-menu-trigger")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .name(label)
            .content(content)
            .focus_handle(&focus)
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    let open = &mut this.panel.sessions.menu.open;
                    if open.take().is_none() {
                        this.open_sessions_menu(&task, None);
                    }
                    cx.notify();
                })
                .ok();
            });
        let at = self.panel.sessions.menu.at.clone();
        // A reveal opens before the trigger was ever drawn: draw again where it landed.
        if self.panel.sessions.menu.open.is_some() && at.get() == Bounds::default() {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        Some(
            div()
                .flex_none()
                .on_children_prepainted(move |bounds, _, _| {
                    if let Some(bounds) = bounds.first() {
                        at.set(*bounds);
                    }
                })
                .child(trigger)
                .into_any_element(),
        )
    }

    pub(crate) fn sessions_menu_popover(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.panel.sessions.menu.open.as_ref()?;
        let (task, query, reveal) = (open.task.clone(), open.query.clone(), open.reveal.clone());
        let shown = self.selected.as_deref() == Some(task.as_str());
        let sessions = self.task_sessions(&task, cx);
        if !shown || sessions.is_empty() {
            self.panel.sessions.menu.open = None;
            return None;
        }
        let view = cx.weak_entity();
        let (typed, closed) = (view.clone(), view);
        let task_of_pick = task.clone();
        let close: Close = Rc::new(move |window, cx| {
            closed
                .update(cx, |this, cx| {
                    if let Some(trigger) = &this.panel.sessions.menu.trigger {
                        window.focus(&trigger.clone(), cx);
                    }
                    this.close_sessions_menu(cx);
                })
                .ok();
        });
        let mut list = self
            .session_list(task_of_pick, &sessions, &query, cx)
            .max_height(MAX_HEIGHT)
            .on_query(move |query, _, cx| {
                let query = query.to_string();
                typed
                    .update(cx, |this, cx| {
                        if let Some(open) = &mut this.panel.sessions.menu.open {
                            open.query = query;
                            cx.notify();
                        }
                    })
                    .ok();
            })
            .on_close({
                let close = close.clone();
                move |window, cx| close(window, cx)
            });
        if let Some(reveal) = reveal {
            list = list.highlight(reveal);
        }
        let trigger = self.panel.sessions.menu.at.get();
        let at = point(trigger.right() - px(WIDTH), trigger.bottom());
        Some(
            point_popover("ade-sessions-menu-popover", at)
                .width(WIDTH)
                .flush(true)
                .body_focus(true)
                .on_close(move |window, cx| close(window, cx))
                .child(mark("ade-sessions-list", div().child(list)))
                .into_any_element(),
        )
    }

    /// The sessions of an archived task, listed in place: Enter or a click resumes one.
    pub(crate) fn inline_sessions(
        &self,
        task_id: &str,
        sessions: &[Session],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (of, query) = &self.panel.sessions.menu.inline;
        let query = if of == task_id {
            query.clone()
        } else {
            String::new()
        };
        let view = cx.weak_entity();
        let task = task_id.to_string();
        let list = self
            .session_list(task.clone(), sessions, &query, cx)
            .first_active()
            .on_query(move |query, _, cx| {
                let inline = (task.clone(), query.to_string());
                view.update(cx, |this, cx| {
                    this.panel.sessions.menu.inline = inline;
                    cx.notify();
                })
                .ok();
            });
        mark("ade-sessions-list", div().px(px(6.)).child(list)).into_any_element()
    }

    /// Rows of `sessions` under `query`, grouped Running and Stopped when both show.
    fn session_list(
        &self,
        task: String,
        sessions: &[Session],
        query: &str,
        cx: &mut Context<Self>,
    ) -> Combobox {
        let total = sessions.len();
        let needle = query.trim().to_lowercase();
        let mut rows: Vec<Row> = sessions.iter().map(|s| self.session_row(s, cx)).collect();
        rows.retain(|row| {
            needle.is_empty()
                || [
                    row.name.as_str(),
                    row.place.as_str(),
                    &row.session.agent_session_id,
                ]
                .iter()
                .any(|field| matches_query(field, &needle))
        });
        rows.sort_by_key(|row| row.session.state != "running");
        let running = rows.iter().filter(|r| r.session.state == "running").count();
        let both = sessions.iter().any(|s| s.state == "running")
            && sessions.iter().any(|s| s.state != "running");
        let heading = |key, count: usize| {
            let count = i64::try_from(count).unwrap_or(i64::MAX);
            t(cx, key, &[("count", Arg::Count(count))])
        };
        let groups = if both {
            vec![
                PickerGroup {
                    id: "running".into(),
                    label: heading(space::ADE_SESSION_LIST_RUNNING_COUNT_LABEL, running).into(),
                },
                PickerGroup {
                    id: "stopped".into(),
                    label: heading(
                        space::ADE_SESSION_LIST_STOPPED_COUNT_LABEL,
                        rows.len() - running,
                    )
                    .into(),
                },
            ]
        } else {
            Vec::new()
        };
        let options: Vec<PickerOption> = rows
            .iter()
            .map(|row| {
                let option = PickerOption::new(row.session.id.clone(), row.name.clone());
                if !both {
                    return option;
                }
                option.group(if row.session.state == "running" {
                    "running"
                } else {
                    "stopped"
                })
            })
            .collect();
        let view = cx.weak_entity();
        let (picked, menued) = (view.clone(), view);
        let drawn = view_rows(rows, &picked);
        combobox("ade-sessions-menu", options, ComboboxLabels::new("", ""))
            .unranked()
            .groups(groups)
            .group_mark("ade-sessions-group")
            .searchable(total >= FILTER_FROM)
            .search_id("ade-sessions-menu-filter")
            .placeholder(t(cx, space::ADE_SESSION_LIST_FILTER_PLACEHOLDER, &[]))
            .empty(t(cx, common::STATE_NO_MATCHES_EMPTY, &[]))
            .step(total)
            .rows("ade-sessions-row", "session-id", drawn)
            .on_select(move |id, window, cx| {
                let id = id.to_string();
                picked
                    .update(cx, |this, cx| {
                        this.pick_session_row(&task, &id, window, cx);
                    })
                    .ok();
            })
            .on_row_menu(move |id, at, window, cx| {
                session_menu(&menued, id, at, window, cx);
            })
    }

    fn session_row(&self, session: &Session, cx: &Context<Self>) -> Row {
        let branch = self
            .archived_branches(&session.task_id, cx)
            .into_iter()
            .find(|b| b.id == session.branch_id)
            .map(|b| b.name)
            .or_else(|| {
                let board = self.board(cx)?;
                let found = board
                    .branches
                    .into_iter()
                    .find(|b| b.id == session.branch_id);
                found.map(|b| b.name)
            })
            .unwrap_or_else(|| t(cx, space::ADE_NEEDS_SCOPE_SPEC_LABEL, &[]));
        let kind = activity_kind(session);
        let at = if session.last_message_at > 0 {
            session.last_message_at
        } else {
            session.last_active_at
        };
        let hint = if session.state == "running" {
            common::ACTION_OPEN_LABEL
        } else if self.archived_task(&session.task_id, cx).is_some() {
            common::ACTION_RESUME_LABEL
        } else {
            common::ACTION_TAKE_OVER_LABEL
        };
        let waiting = if session.waiting_on.is_empty() {
            String::new()
        } else {
            let what = [("what", Arg::Text(session.waiting_on.clone()))];
            t(cx, space::ADE_WAITING_ON_WHAT_LABEL, &what)
        };
        let tool = if session.last_tool.is_empty() {
            String::new()
        } else {
            let tool = [("tool", Arg::Text(tool_label(&session.last_tool)))];
            t(cx, space::ADE_SESSION_LIST_LAST_TOOL_LABEL, &tool)
        };
        let chip = [OpKind::RestartSession, OpKind::CloseSession]
            .into_iter()
            .find(|kind| self.running(*kind, &session.id));
        Row {
            kind,
            name: self.tab_name(session, cx),
            place: format!("{branch} · {}", short_id(&session.id)),
            state: keyed(kind.label_key(), cx),
            ago: relative(at, cx),
            hint: t(cx, hint, &[]),
            waiting,
            tool,
            pending: self.panel.sessions.menu.taking(&session.id),
            chip,
            session: session.clone(),
        }
    }

    fn pick_session_row(
        &mut self,
        task_id: &str,
        session_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_sessions_menu(cx);
        let running = self
            .sessions(cx)
            .iter()
            .any(|s| s.id == session_id && s.state == "running");
        if running {
            self.panel.sessions.pick(task_id, session_id);
            self.panel.sessions.request_focus(task_id);
        } else {
            let window = window.window_handle().window_id();
            self.take_over(task_id.to_string(), session_id.to_string(), window, cx);
        }
    }

    /// Continues a session in an interactive terminal, waiting while its worktree prepares.
    pub(crate) fn take_over(
        &mut self,
        task_id: String,
        session_id: String,
        window: gpui::WindowId,
        cx: &mut Context<Self>,
    ) {
        if self.panel.sessions.menu.taking(&session_id) {
            return;
        }
        self.panel.sessions.clear_error(&task_id);
        let id = session_id.clone();
        // An archived task comes back before its session does.
        let restored = self
            .archived_task(&task_id, cx)
            .is_some()
            .then(|| restore_call(&task_id, cx));
        let task = cx.spawn(async move |this, cx| {
            if let Some(call) = restored {
                if let Err(error) = call.await {
                    this.update(cx, |this, cx| {
                        this.panel.sessions.menu.taking = None;
                        this.panel.sessions.set_error(task_id, error_text(&error));
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            } else if !ensure_services(&this, &task_id, cx).await {
                this.update(cx, |this, cx| {
                    this.panel.sessions.menu.taking = None;
                    cx.notify();
                })
                .ok();
                return;
            }
            let launched = when_prepared(cx, |cx| {
                let args = TakeOverArgs {
                    session_id: id.clone(),
                    stop_if_running: true,
                };
                client::call(bridge::ADE_TASK_SERVICE_TAKE_OVER, (args,), cx).wait()
            })
            .await;
            this.update(cx, |this, cx| {
                this.panel.sessions.menu.taking = None;
                match launched {
                    Ok(launch) => {
                        if !launch.terminal_id.is_empty() {
                            open_agent_terminal(&launch, &this.window_key, cx);
                        }
                        this.panel.show_session(&task_id, &launch.session_id);
                    }
                    Err(error) => {
                        let message = error_text(&error);
                        if task_id.is_empty() {
                            kira_core::view::toasts::toast_error(window, message, cx);
                        } else {
                            this.panel.sessions.set_error(task_id, message);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        });
        self.panel.sessions.menu.taking = Some((session_id, task));
        cx.notify();
    }
}

/// Repeats a launch while a fresh worktree's prepare script holds it.
pub(crate) async fn when_prepared<F>(
    cx: &mut AsyncApp,
    mut call: impl FnMut(&mut App) -> F,
) -> Result<Launch, CallError>
where
    F: Future<Output = Result<Launch, CallError>>,
{
    loop {
        let call = cx.update(&mut call);
        match call.await {
            Err(error) if error.to_string().starts_with("E_PREPARING:") => {
                cx.background_executor().timer(PREPARE_RETRY).await;
            }
            launched => return launched,
        }
    }
}

/// Draws each row from the words read for it.
fn view_rows(
    rows: Vec<Row>,
    view: &WeakEntity<PlanView>,
) -> impl Fn(&PickerOption, bool, &mut Window, &mut App) -> AnyElement + 'static {
    let view = view.clone();
    move |option, active, _, cx| {
        let Some(row) = rows.iter().find(|r| r.session.id == option.value.as_ref()) else {
            return div().into_any_element();
        };
        draw_row(row, active, &view, cx)
    }
}

fn draw_row(row: &Row, active: bool, view: &WeakEntity<PlanView>, cx: &App) -> AnyElement {
    let session = &row.session;
    let muted = colours::FG_MUTED.hsla();
    let warn = session.state == "running" && row.kind == ActivityKind::Input;
    let head = div()
        .flex()
        .items_center()
        .gap_1()
        .child(activity_icon(row.kind))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(text(row.name.clone())),
        )
        .child(
            div()
                .flex_none()
                .text_color(muted)
                .child(text(row.ago.clone())),
        );
    let more_view = view.clone();
    let id = session.id.clone();
    let more = action_button(SharedString::from("ade-sessions-row-more"))
        .focus_key(SharedString::from(format!("ade-sessions-row-more-{id}")))
        .icon("ellipsis")
        .name(t(cx, common::MORE_ACTIONS_TOOLTIP, &[]))
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::IconSm)
        .data("session-id", id.clone())
        .on_press(move |window, cx| {
            let at = window.mouse_position();
            session_menu(&more_view, &id, at, window, cx);
        });
    let meta = div()
        .flex()
        .items_center()
        .gap_1()
        .text_color(muted)
        .child(mark(
            "ade-sessions-row-state",
            div()
                .flex_none()
                .when(warn, |d| d.text_color(colours::WARN.hsla()))
                .child(text(row.state.clone())),
        ))
        .child(div().min_w_0().truncate().child(text(row.place.clone())))
        .children((!row.waiting.is_empty()).then(|| {
            mark(
                "ade-session-status",
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(colours::FG.hsla())
                    .child(text(row.waiting.clone())),
            )
        }))
        .children((!row.tool.is_empty()).then(|| {
            mark(
                "ade-session-last-tool",
                div().min_w_0().truncate().child(text(row.tool.clone())),
            )
        }))
        .children(row.chip.map(|kind| crate::ops::chip(kind, cx)))
        .child(div().flex_1())
        .children(row.pending.then(|| icon("loading")))
        .children((active && !row.pending).then(|| {
            mark(
                "ade-sessions-row-hint",
                div().flex_none().child(text(row.hint.clone())),
            )
        }))
        .child(
            div()
                .id(ElementId::Name(format!("more-{}", session.id).into()))
                .flex_none()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(more),
        );
    let said = (!session.last_message.is_empty()).then(|| {
        let label = t(cx, space::ADE_SESSION_LIST_LAST_SAID_LABEL, &[]);
        mark(
            "ade-session-last-said",
            div()
                .line_clamp(2)
                .child(text(format!("{label} {}", session.last_message))),
        )
    });
    div()
        .flex()
        .flex_col()
        .text_scale(TextSize::Sm)
        .child(head)
        .child(meta)
        .children(said)
        .into_any_element()
}

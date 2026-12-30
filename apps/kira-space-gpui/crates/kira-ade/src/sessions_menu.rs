//! The Sessions dropdown of a task: every session in scope, Running then Stopped, and Take over.

use crate::launch::open_launch_menu;
use kira_core::behaviour::action::AsyncAction;
use kira_ui::controls::inked;
use kira_ui::controls::sized_of;
use kira_ui::list::row_action;
use kira_ui::overlay::tooltip::tooltip_card;
use kira_ui::scale::{IconSize, SESSIONS_MENU_MAX_H, SESSIONS_MENU_W, Space};
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, SharedString, Styled as _, WeakEntity, Window, div, point,
    prelude::FluentBuilder as _, px,
};
use kira_ade_state::activity::{ActivityKind, activity_kind};
use kira_core::behaviour::query::matches_query;
use kira_core::text::t;
use kira_core::view::agent_start::when_prepared;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, error::error_text};
use kira_ui::controls::hint;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, clipped, data_of, subtle};
use kira_ui::overlay::float::Draft;
use kira_ui::overlay::point_popover;
use kira_ui::picker::{Combobox, ComboboxLabels, PickerGroup, PickerOption, combobox};
use kira_ui::style::revealed;
use kira_ui::tokens::colours;
use kira_ui::{KiraStyle as _, Side, TextSize, icon, mark, sr_only};
use kira_wire::adewire::{Session, TakeOverArgs};
use kira_wire::bridge;

use crate::activity::{relative, tool_label};
use crate::archived::restore_call;
use crate::ops::OpKind;
use crate::plan::{PlanView, open_agent_terminal};
use crate::services::ensure_services;
use crate::sessions::{activity_icon, agent_glyph, by_recent, session_menu};
use crate::text::keyed;

/// Rows from which the list offers a filter.
const FILTER_FROM: usize = 6;
/// The list's leading row, beside the sessions.
const NEW_SESSION_ROW: &str = "ade-sessions-new";
type Close = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
pub(crate) struct Menu {
    open: Option<Open>,
    /// The trigger's place, as last drawn.
    at: Rc<Cell<Bounds<Pixels>>>,
    trigger: Option<FocusHandle>,
    /// Take overs in flight by session; dropping one cancels its call.
    taking: HashMap<String, AsyncAction>,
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
        self.taking
            .get(session_id)
            .is_some_and(AsyncAction::pending)
    }
}

/// The "New session" row; `reason` says why the task can launch nothing.
struct NewRow {
    label: String,
    reason: Option<String>,
}

/// One row's words, read before the list draws.
struct Row {
    session: Session,
    kind: ActivityKind,
    name: String,
    /// The agent's product name: what the filter matches.
    product: String,
    place: String,
    repo: String,
    state: String,
    ago: String,
    hint: String,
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

    /// The session bar's one button: it opens the list, or the launch menu while the task has
    /// no session to list.
    /// Gives the focus back to the list's button and closes the list.
    fn leave_sessions_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(trigger) = &self.panel.sessions.menu.trigger {
            window.focus(&trigger.clone(), cx);
        }
        self.close_sessions_menu(cx);
    }

    pub(crate) fn sessions_menu_trigger(
        &self,
        task_id: &str,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sessions = self.task_sessions(task_id, cx);
        let listed = !sessions.is_empty();
        let usable = listed || self.launch_usable(task_id, cx);
        let attention = sessions.iter().any(|s| {
            s.state == "running" && s.id != current && activity_kind(s) == ActivityKind::Input
        });
        let label = if usable {
            t(cx, space::ADE_SESSION_LIST_TRIGGER_LABEL, &[])
        } else {
            t(cx, space::ADE_TASK_LAUNCH_REASON_NO_WORKTREE_LABEL, &[])
        };
        let content = kira_ui::row(Space::S2)
            .when(attention, |row| {
                row.child(mark(
                    "ade-sessions-menu-attention",
                    div().child(activity_icon(ActivityKind::Input)),
                ))
            })
            .child(icon("add"))
            .child(icon("chevron-down").sized(IconSize::Sm));
        let view = cx.weak_entity();
        let task = task_id.to_string();
        let mut trigger = action_button("ade-sessions-menu-trigger")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .name(label.clone())
            .tooltip(tooltip_card(label))
            .disabled(!usable)
            .data("haspopup", "menu")
            .expanded(
                self.panel
                    .sessions
                    .menu
                    .open
                    .as_ref()
                    .is_some_and(|open| open.task == task_id),
            )
            .content(content)
            .on_press_at(move |bounds, window, cx| {
                if !listed {
                    open_launch_menu(&view, &task, bounds, window, cx);
                    return;
                }
                view.update(cx, |this, cx| {
                    let open = &mut this.panel.sessions.menu.open;
                    if open.take().is_none() {
                        this.open_sessions_menu(&task, None);
                    }
                    cx.notify();
                })
                .ok();
            });
        if let Some(focus) = &self.panel.sessions.menu.trigger {
            trigger = trigger.focus_handle(focus);
        }
        let at = self.panel.sessions.menu.at.clone();
        // A reveal opens before the trigger was ever drawn: draw again where it landed.
        if self.panel.sessions.menu.open.is_some() && at.get() == Bounds::default() {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        div()
            .flex_none()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(bounds) = bounds.first() {
                    at.set(*bounds);
                }
            })
            .child(trigger)
            .into_any_element()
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
        let new_row = NewRow {
            label: t(cx, space::ADE_SESSION_LIST_NEW_LABEL, &[]),
            reason: (!self.launch_usable(&task, cx))
                .then(|| t(cx, space::ADE_TASK_LAUNCH_REASON_NO_WORKTREE_LABEL, &[])),
        };
        let on_screen = self
            .picked_session(&task, &self.running_sessions(&task, cx))
            .map(|s| s.id);
        let view = cx.weak_entity();
        let (typed, closed) = (view.clone(), view);
        let task_of_pick = task.clone();
        let close: Close = Rc::new(move |window, cx| {
            closed
                .update(cx, |this, cx| this.leave_sessions_menu(window, cx))
                .ok();
        });
        let mut list = self
            .session_list(task_of_pick, &sessions, &query, Some(new_row), cx)
            .max_height(SESSIONS_MENU_MAX_H)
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
        if let Some(reveal) = reveal.or(on_screen) {
            list = list.highlight(reveal);
        }
        let trigger = self.panel.sessions.menu.at.get();
        let at = point(trigger.right() - px(SESSIONS_MENU_W), trigger.bottom());
        Some(
            point_popover("ade-sessions-menu-popover", at)
                .width(SESSIONS_MENU_W)
                .flush(true)
                .draft(Draft::None)
                .toggle(self.panel.sessions.menu.at.clone())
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
        focus: bool,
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
        let mut list = self
            .session_list(task.clone(), sessions, &query, None, cx)
            .first_active()
            .on_query(move |query, _, cx| {
                let inline = (task.clone(), query.to_string());
                view.update(cx, |this, cx| {
                    this.panel.sessions.menu.inline = inline;
                    cx.notify();
                })
                .ok();
            });
        if !focus {
            list = list.without_autofocus();
        }
        // The list keeps its cap, filter and cursor in element state: one state per task.
        let body = kira_ui::column(Space::S0)
            .id(ElementId::Name(format!("inline-sessions-{task_id}").into()))
            .flex_1()
            .min_h_0()
            .pad_x(Space::S3)
            .child(list);
        mark("ade-sessions-list", body).into_any_element()
    }

    /// Rows of `sessions` under `query`, grouped Running and Stopped when both show.
    fn session_list(
        &self,
        task: String,
        sessions: &[Session],
        query: &str,
        new_row: Option<NewRow>,
        cx: &mut Context<Self>,
    ) -> Combobox {
        let total = sessions.len();
        let needle = query.trim().to_lowercase();
        let mut rows: Vec<Row> = sessions
            .iter()
            .map(|s| self.session_row(s, sessions, cx))
            .collect();
        rows.retain(|row| {
            needle.is_empty()
                || [
                    row.name.as_str(),
                    row.place.as_str(),
                    row.repo.as_str(),
                    row.product.as_str(),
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
        let lead = usize::from(new_row.is_some());
        let mut options: Vec<PickerOption> = new_row
            .iter()
            .map(|new_row| {
                PickerOption::new(NEW_SESSION_ROW, new_row.label.clone())
                    .testid(NEW_SESSION_ROW)
                    .disabled(new_row.reason.is_some())
            })
            .collect();
        options.extend(rows.iter().map(|row| {
            let option = PickerOption::new(row.session.id.clone(), row.name.clone());
            if !both {
                return option;
            }
            option.group(if row.session.state == "running" {
                "running"
            } else {
                "stopped"
            })
        }));
        let view = cx.weak_entity();
        let (picked, menued) = (view.clone(), view);
        let drawn = view_rows(rows, new_row, &picked);
        combobox("ade-sessions-menu", options, ComboboxLabels::new("", ""))
            .unranked()
            .groups(groups)
            .group_mark("ade-sessions-group")
            .quiet_headings()
            .searchable(total >= FILTER_FROM)
            .search_id("ade-sessions-menu-filter")
            .first_active()
            .rest_from(lead)
            .placeholder(t(cx, space::ADE_SESSION_LIST_FILTER_PLACEHOLDER, &[]))
            .empty(t(cx, common::STATE_NO_MATCHES_EMPTY, &[]))
            .step(total + lead)
            .rows("ade-sessions-row", "session-id", drawn)
            .on_select(move |id, window, cx| {
                let id = id.to_string();
                if id == NEW_SESSION_ROW {
                    new_session(&picked, task.clone(), window, cx);
                    return;
                }
                picked
                    .update(cx, |this, cx| {
                        this.pick_session_row(&task, &id, window, cx);
                    })
                    .ok();
            })
            .on_row_menu(move |id, at, window, cx| {
                if id != NEW_SESSION_ROW {
                    session_menu(&menued, id, at, window, cx);
                }
            })
    }

    fn session_row(&self, session: &Session, all: &[Session], cx: &Context<Self>) -> Row {
        let found = self
            .archived_branches(&session.task_id, cx)
            .into_iter()
            .find(|b| b.id == session.branch_id)
            .map(|b| (b.name, b.code_repo_id))
            .or_else(|| {
                let board = self.board(cx)?;
                let found = board.branches.iter().find(|b| b.id == session.branch_id);
                found.map(|b| (b.name.clone(), b.code_repo_id.clone()))
            });
        let repo = found
            .as_ref()
            .map_or_else(String::new, |(_, repo)| self.repo_name(repo, cx));
        let branch = found.map_or_else(
            || t(cx, space::ADE_NEEDS_SCOPE_SPEC_LABEL, &[]),
            |(name, _)| name,
        );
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
            name: self.tab_name(session, all, cx),
            product: self.agent_product(&session.provider, cx),
            place: branch,
            repo,
            state: keyed(kind.label_key(), cx),
            ago: relative(at, cx),
            hint: t(cx, hint, &[]),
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
            self.panel.show_session(task_id, session_id);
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
        let (id, own) = (session_id.clone(), session_id.clone());
        // An archived task comes back before its session does.
        let restored = self
            .archived_task(&task_id, cx)
            .is_some()
            .then(|| restore_call(&task_id, cx));
        let taking = &mut self.panel.sessions.menu.taking;
        taking.retain(|_, run| run.pending());
        let taking = taking.entry(session_id);
        taking.or_default().run(
            cx,
            move |this: &mut Self| {
                this.panel
                    .sessions
                    .menu
                    .taking
                    .entry(own.clone())
                    .or_default()
            },
            |cx| {
                let task = cx.spawn(async move |this, cx| {
                    if let Some(call) = restored {
                        if let Err(error) = call.await {
                            this.update(cx, |this, cx| {
                                this.panel.sessions.set_error(task_id, error_text(&error));
                                cx.notify();
                            })
                            .ok();
                            return;
                        }
                    } else if !ensure_services(&this, &task_id, cx).await {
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
                async move {
                    task.await;
                    Ok(())
                }
            },
            |(), _, _| {},
        );
    }
}

/// Closes the list and opens the launch menu under its button, once the list's keys are done.
fn new_session(view: &WeakEntity<PlanView>, task: String, window: &mut Window, cx: &mut App) {
    let Ok(bounds) = view.update(cx, |this, cx| {
        this.leave_sessions_menu(window, cx);
        this.panel.sessions.menu.at.get()
    }) else {
        return;
    };
    let view = view.clone();
    window.defer(cx, move |window, cx| {
        open_launch_menu(&view, &task, bounds, window, cx);
    });
}

/// The launch row, in the accent and ruled off from the sessions under it.
fn draw_new_row(new_row: &NewRow) -> AnyElement {
    let ink = if new_row.reason.is_some() {
        colours::FG_SUBTLE
    } else {
        colours::ACCENT
    };
    let head = kira_ui::ruled_row(Side::Bottom, Space::S3, None)
        .pb(Space::S2.px())
        .child(icon("add").sized(IconSize::Sm).ink(ink.hsla()))
        .child(inked(ink, new_row.label.clone()))
        .children(
            new_row
                .reason
                .clone()
                .map(|reason| hint(reason).min_w_0().truncate()),
        );
    head.into_any_element()
}

/// Draws each row from the words read for it.
fn view_rows(
    rows: Vec<Row>,
    new_row: Option<NewRow>,
    view: &WeakEntity<PlanView>,
) -> impl Fn(&PickerOption, bool, &mut Window, &mut App) -> AnyElement + 'static {
    let view = view.clone();
    move |option, active, _, cx| {
        if let Some(new_row) = new_row.as_ref().filter(|_| option.value == NEW_SESSION_ROW) {
            return draw_new_row(new_row);
        }
        let Some(row) = rows.iter().find(|r| r.session.id == option.value.as_ref()) else {
            return div().into_any_element();
        };
        draw_row(row, active, &view, cx)
    }
}

fn draw_row(row: &Row, active: bool, view: &WeakEntity<PlanView>, cx: &App) -> AnyElement {
    let session = &row.session;
    let running = session.state == "running";
    let warn = running && row.kind == ActivityKind::Input;
    // A stopped session reads quieter all through.
    let (name_ink, meta_ink) = if running {
        (colours::FG, colours::FG_MUTED)
    } else {
        (colours::FG_MUTED, colours::FG_SUBTLE)
    };
    let more_view = view.clone();
    let id = session.id.clone();
    let more = action_button(SharedString::from("ade-sessions-row-more"))
        .focus_key(SharedString::from(format!("ade-sessions-row-more-{id}")))
        .icon("ellipsis")
        .name(t(cx, common::MORE_ACTIONS_TOOLTIP, &[]))
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::IconDense)
        .data("session-id", id.clone())
        .on_press_at(move |bounds, window, cx| {
            let at = bounds.bottom_left();
            session_menu(&more_view, &id, at, window, cx);
        });
    let kept = row_action(more).id(ElementId::Name(format!("more-{}", session.id).into()));
    let kept = if active {
        kept.into_any_element()
    } else {
        revealed(kept, "ade-sessions-row").into_any_element()
    };
    let lead = div()
        .flex()
        .flex_none()
        .justify_center()
        .w(Space::S6.px())
        .child(activity_icon(row.kind));
    let head = kira_ui::row(Space::S3)
        .child(lead)
        .child(mark(
            "ade-session-agent",
            div().flex_none().child(
                icon(agent_glyph(&session.provider))
                    .sized(IconSize::Sm)
                    .ink(name_ink.hsla()),
            ),
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(name_ink.hsla())
                .child(data_of(clipped(row.name.clone()))),
        )
        // The menu button comes first, so ages line up with the words under them.
        .child(div().flex_none().child(kept))
        .child(subtle(row.ago.clone()).flex_none());
    // The activity mark says the state; only a wait for input is also worded.
    let state = if warn {
        inked(colours::WARN, row.state.clone())
            .flex_none()
            .into_any_element()
    } else {
        sr_only(row.state.clone()).into_any_element()
    };
    let said = crate::plan::said::LastSaid::of(session);
    // A running agent with no reply says so at the end of the line; a stopped one gets nothing.
    let waiting = (running && said.text.is_empty())
        .then(|| crate::plan::said::said_box("ade-session-last-said", &said, true, cx));
    let meta = kira_ui::row(Space::S3)
        .child(inked(meta_ink, row.place.clone()).min_w_0().truncate())
        .children((!row.repo.is_empty()).then(|| subtle(row.repo.clone()).flex_none()))
        .children((!row.tool.is_empty()).then(|| {
            mark(
                "ade-session-last-tool",
                subtle(row.tool.clone()).min_w_0().truncate(),
            )
        }))
        .children(row.chip.map(|kind| crate::ops::chip(kind, cx)))
        // After the words, so a state only spoken takes no room before them.
        .child(mark(
            "ade-sessions-row-state",
            div().flex_none().child(state),
        ))
        .child(div().flex_1())
        .children(waiting.map(|w| div().flex_none().child(w)))
        .children(row.pending.then(|| {
            icon("loading")
                .sized(IconSize::Sm)
                .ink(colours::FG_MUTED.hsla())
        }))
        .children((active && !row.pending).then(|| {
            mark(
                "ade-sessions-row-hint",
                inked(colours::ACCENT, row.hint.clone()).flex_none(),
            )
        }));
    let reply = (!said.text.is_empty())
        .then(|| crate::plan::said::said_box("ade-session-last-said", &said, running, cx));
    // The lines under the name start where it does.
    let indent = Space::S6.px() + Space::S3.px() * 2.0 + IconSize::Sm.px();
    kira_ui::column(Space::S0)
        .group("ade-sessions-row")
        .child(head)
        .child(sized_of(TextSize::Sm, meta).pl(indent))
        .children(reply.map(|reply| div().pl(indent).child(reply)))
        .into_any_element()
}

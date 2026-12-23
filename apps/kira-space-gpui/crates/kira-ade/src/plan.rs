//! The Plan: day bands of task cards, over the board and the reads around it.

mod day;
mod drag;
mod fold;
mod model;
mod row;

use day::DayOff;
use drag::{Dragged, PlanDrag};
use fold::FoldToggle;

use std::collections::{HashMap, HashSet};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Window, WindowId, div, px,
};
use kira_ade_state::board::calendar::LATER;
use kira_ade_state::board::drop::DropTarget;
use kira_ade_state::board::needs::{WaitKind, WaitTone};
use kira_core::behaviour::action::AsyncAction;
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::{self, Keep};
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{BadgeVariant, ButtonSize, action_button, badge};
use kira_ui::overlay::{ToastData, ToastKind, tooltip, tooltip_card};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{
    Board, ChangeRequestsResult, HistoryResult, RefreshArgs, RemoteOpError, ReposResult,
    SessionsResult,
};
use kira_wire::approvals::Item;
use kira_wire::bridge;

use self::model::{BandModel, Card, HistoryLine, Inputs, PlanModel, more_label};
use crate::text::{count, keyed};

struct Queries {
    board: Query<Board>,
    sessions: Query<SessionsResult>,
    history: Query<HistoryResult>,
    change_requests: Query<ChangeRequestsResult>,
    repos: Query<ReposResult>,
    approvals: Query<Vec<Item>>,
}

/// A read with no arguments, renewed by the pushes of its service.
macro_rules! read {
    ($method:expr, $cx:expr) => {
        Query::new(&Key::new($method, &[])?, Keep::Idle, $cx)
    };
}

impl Queries {
    fn new(cx: &mut Context<PlanView>) -> Result<Self, serde_json::Error> {
        Ok(Self {
            board: read!(bridge::ADE_TASK_SERVICE_BOARD, cx),
            sessions: read!(bridge::ADE_TASK_SERVICE_SESSIONS, cx),
            history: read!(bridge::ADE_TASK_SERVICE_HISTORY, cx),
            change_requests: read!(bridge::ADE_TASK_SERVICE_CHANGE_REQUESTS, cx),
            repos: read!(bridge::ADE_TASK_SERVICE_REPOS, cx),
            approvals: read!(bridge::APPROVALS_SERVICE_LIST, cx),
        })
    }
}

pub(crate) struct PlanView {
    queries: Option<Queries>,
    selected: Option<String>,
    /// Tasks whose folded branch rows are open.
    unfolded: HashSet<String>,
    show_all: bool,
    show_history: bool,
    scroll: ScrollHandle,
    refresh: AsyncAction,
    drag: PlanDrag,
    day_off: DayOff,
    _subscriptions: Vec<Subscription>,
}

impl PlanView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let queries = Queries::new(cx)
            .map_err(|error| kira_core::log::warn("ade", "plan reads", Some(&error)))
            .ok();
        let mut subscriptions = vec![SettingsStore::observe(cx)];
        if let Some(queries) = &queries {
            subscriptions.extend([
                queries.board.observe(cx),
                queries.sessions.observe(cx),
                queries.history.observe(cx),
                queries.change_requests.observe(cx),
                queries.repos.observe(cx),
                queries.approvals.observe(cx),
            ]);
        }
        Self {
            queries,
            selected: None,
            unfolded: HashSet::new(),
            show_all: false,
            show_history: false,
            scroll: ScrollHandle::new(),
            drag: PlanDrag::default(),
            day_off: DayOff::default(),
            refresh: AsyncAction::default(),
            _subscriptions: subscriptions,
        }
    }

    /// `None` until the board has loaded.
    fn model(&self, cx: &Context<Self>) -> Option<PlanModel> {
        let queries = self.queries.as_ref()?;
        let board = queries.board.state(cx).data?;
        let no_requests = std::collections::BTreeMap::new();
        let change_requests: HashMap<_, _> = queries
            .change_requests
            .state(cx)
            .data
            .map_or(&no_requests, |r| &r.branches)
            .iter()
            .map(|(id, request)| (id.clone(), request.clone()))
            .collect();
        let approval_tasks: HashSet<String> = queries
            .approvals
            .state(cx)
            .data
            .into_iter()
            .flatten()
            .map(|item| item.origin.task.clone())
            .filter(|task| !task.is_empty())
            .collect();
        let inputs = Inputs {
            board,
            sessions: queries
                .sessions
                .state(cx)
                .data
                .map_or(&[], |r| r.sessions.as_slice()),
            history: queries
                .history
                .state(cx)
                .data
                .map_or(&[], |r| r.history.as_slice()),
            change_requests: &change_requests,
            approval_tasks: &approval_tasks,
            repos: queries
                .repos
                .state(cx)
                .data
                .map_or(&[], |r| r.repos.as_slice()),
            show_all: self.show_all,
            show_history: self.show_history,
        };
        Some(PlanModel::build(&inputs, cx))
    }

    fn toggle_fold(&mut self, task_id: &str, cx: &mut Context<Self>) {
        if !self.unfolded.remove(task_id) {
            self.unfolded.insert(task_id.to_string());
        }
        cx.notify();
    }

    fn toolbar(&self, model: &PlanModel, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let history_label = if self.show_history {
            t(cx, space::ADE_PLAN_HISTORY_HIDE_LABEL, &[])
        } else if model.history_count > 0 {
            let history = t(cx, common::MODULE_HISTORY_LABEL, &[]);
            format!("{history} {}", model.history_count)
        } else {
            t(cx, common::MODULE_HISTORY_LABEL, &[])
        };
        let tasks = t(
            cx,
            space::ADE_PLAN_VIEW_ARCHIVED_TASKS_LABEL,
            &[("count", count(model.history_count))],
        );
        let days = usize::try_from(model.history_days).unwrap_or_default();
        let history_tip = t(
            cx,
            space::ADE_PLAN_VIEW_HISTORY_DAYS_TOOLTIP,
            &[("tasks", Arg::Text(tasks)), ("count", count(days))],
        );
        let load = {
            action_button("ade-load-history")
                .label(history_label)
                .icon("history")
                .pressed(self.show_history)
                .tooltip(tooltip_card(history_tip))
                .on_press(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.show_history = !this.show_history;
                        cx.notify();
                    });
                })
        };
        div()
            .flex()
            .flex_row()
            .gap_2()
            .p_2()
            .child(load)
            .child(self.refresh_button(model, cx))
    }

    /// "Load all" and "Collapse" below the bands.
    fn footer(&self, model: &PlanModel, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let show_all = move |show: bool| {
            let view = view.clone();
            move |_: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |this, cx| {
                    this.show_all = show;
                    cx.notify();
                });
            }
        };
        let more = (model.hidden_count > 0).then(|| {
            let label = t(
                cx,
                space::ADE_PLAN_VIEW_LOAD_ALL_LABEL,
                &[("count", count(model.hidden_count))],
            );
            action_button("ade-load-all")
                .label(label)
                .icon("arrow-down")
                .on_press(show_all(true))
        });
        let collapse = model.can_collapse.then(|| {
            let label = t(
                cx,
                space::ADE_PLAN_VIEW_COLLAPSE_LABEL,
                &[("count", count(kira_ade_state::board::timeline::ITEM_LIMIT))],
            );
            action_button("ade-collapse")
                .label(label)
                .icon("fold")
                .on_press(show_all(false))
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .py_2()
            .children(more)
            .children(collapse)
    }

    fn refresh_button(
        &self,
        model: &PlanModel,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();
        let tip = if model.updating.is_empty() {
            t(cx, common::REFRESH_ALL_LABEL, &[])
        } else {
            let repos = model.updating.join(", ");
            t(
                cx,
                space::ADE_PLAN_REFRESH_ALL_UPDATING_TOOLTIP,
                &[("repos", Arg::Text(repos))],
            )
        };
        let mut button = action_button("ade-refresh-all")
            .label(t(cx, common::REFRESH_ALL_LABEL, &[]))
            .icon("refresh")
            .size(ButtonSize::KiraIcon)
            .pending(self.refresh.pending())
            .tooltip(tooltip_card(tip))
            .on_press(move |window, cx| {
                let window = window.window_handle().window_id();
                view.update(cx, |this, cx| this.refresh_all(window, cx));
            });
        if !model.updating.is_empty() {
            button = button.data("updating", "true");
        }
        button
    }

    /// Fetches every repo the board holds; a failure is a toast per repo.
    fn refresh_all(&mut self, window: WindowId, cx: &mut Context<Self>) {
        let Some(board) = self.queries.as_ref().and_then(|q| q.board.state(cx).data) else {
            return;
        };
        let ids: Vec<String> = board.repos.iter().map(|r| r.code_repo_id.clone()).collect();
        let args = RefreshArgs {
            code_repo_ids: ids.clone(),
        };
        self.refresh.run(
            cx,
            |this: &mut Self| &mut this.refresh,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_REFRESH, (args,), cx);
                async move { Ok(call.await) }
            },
            move |result, this, cx| {
                let failures: Vec<(String, String)> = match result {
                    Ok(done) => done
                        .repos
                        .into_iter()
                        .filter_map(|repo| {
                            let error = repo.error?;
                            Some((repo.code_repo_id, remote_error_text(&error, cx)))
                        })
                        .collect(),
                    Err(error) => {
                        let message = error_text(&error);
                        ids.into_iter().map(|id| (id, message.clone())).collect()
                    }
                };
                this.fail(window, failures, cx);
            },
        );
        cx.notify();
    }

    fn fail(&self, window: WindowId, failures: Vec<(String, String)>, cx: &mut Context<Self>) {
        let Some(overlays) = OverlayRegistry::of(window, cx) else {
            return;
        };
        let repos = self
            .queries
            .as_ref()
            .and_then(|q| q.repos.state(cx).data)
            .map(|r| r.repos.clone())
            .unwrap_or_default();
        for (code_repo_id, message) in failures {
            let title = t(
                cx,
                common::DASH_PAIR_LABEL,
                &[
                    ("first", Arg::Text(model::repo_label(&repos, &code_repo_id))),
                    ("second", Arg::Text(message)),
                ],
            );
            overlays.toasts.update(cx, |toasts, cx| {
                toasts.push(ToastData::new(ToastKind::Error, title), None, cx);
            });
        }
    }

    fn card(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let selected = self.selected.as_deref() == Some(&task_id);
        let open = self.unfolded.contains(&task_id);
        let head = self.card_head(card, cx);
        let rows = card
            .rows
            .iter()
            .filter(|row| open || !row.folded)
            .map(|row| row::draw(row, cx));
        let fold = (card.hidden_rows > 0).then(|| {
            let view = cx.entity();
            let task_id = task_id.clone();
            let label = if open {
                t(cx, common::ACTION_SHOW_LESS_LABEL, &[])
            } else {
                more_label(card.hidden_rows, cx)
            };
            FoldToggle::new(task_id.clone(), open, label, move |_, cx| {
                view.update(cx, |this, cx| this.toggle_fold(&task_id, cx));
            })
        });
        let body = div()
            .flex()
            .flex_col()
            .rounded_sm()
            .border_1()
            .border_color(if selected {
                colours::ACCENT.hsla()
            } else {
                colours::BORDER.hsla()
            })
            .bg(colours::BG_ELEVATED.hsla())
            .child(head)
            .children(rows)
            .children(fold);
        let dragged = Dragged {
            task_id: task_id.clone(),
            title: card.title.clone(),
        };
        let body = body
            .id(SharedString::from(format!("ade-card-{task_id}")))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
        let mut card_mark = mark("ade-card", body).data("task-id", task_id.clone());
        if selected {
            card_mark = card_mark.data("selected", "true").data("current", "true");
        }
        mark("ade-task", card_mark).data("task-id", task_id)
    }

    /// Two lines: the title and key, then the status cell, schedule and estimate.
    fn card_head(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(mark(
                "ade-card-title",
                div()
                    .id(SharedString::from(format!(
                        "ade-card-title-{}",
                        card.task_id
                    )))
                    .flex_1()
                    .truncate()
                    .tooltip(tooltip(card.title.clone(), None))
                    .child(text(card.title.clone())),
            ))
            .when(!card.key.is_empty(), |line| {
                line.child(mark(
                    "ade-task-key",
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(card.key.clone())),
                ))
            });
        let chips = card.chips.iter().enumerate().map(|(i, kind)| {
            let testid = if i == 0 {
                "ade-task-status"
            } else {
                "ade-task-status-extra"
            };
            chip(testid, *kind, cx)
        });
        let cell = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .when(!card.step.is_empty(), |cell| {
                cell.child(mark("ade-task-step", div().child(text(card.step.clone()))))
            })
            .children(chips)
            .when(card.chips.is_empty() && card.parked, |cell| {
                cell.child(
                    badge("ade-task-status")
                        .attr("kind", "parked")
                        .attr("tone", "")
                        .label(t(cx, space::ADE_BOARD_NO_TRACKING_LABEL, &[])),
                )
            })
            .when(card.more_chips > 0, |cell| {
                cell.child(badge("ade-task-status-more").label(format!("+{}", card.more_chips)))
            });
        let second = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(mark("ade-status-cell", cell))
            .child(mark(
                "ade-card-meta",
                div()
                    .flex_1()
                    .truncate()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(card.meta.clone())),
            ))
            .when(!card.estimate.is_empty(), |line| {
                line.child(mark(
                    "ade-card-est",
                    div().child(text(card.estimate.clone())),
                ))
            });
        let head = div()
            .id(SharedString::from(format!("ade-card-head-{task_id}")))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(44.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(task_id.clone());
                cx.notify();
            }))
            .child(mark("ade-row-lead", div().flex_none().w(px(24.))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(title)
                    .child(second),
            );
        mark("ade-card-head", head)
    }

    fn history_row(&self, item: &HistoryLine, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = item.task_id.clone();
        let glyph = if item.merged { "check" } else { "archive" };
        let body = div()
            .id(SharedString::from(format!("ade-history-{}", item.task_id)))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .cursor_pointer()
            .text_color(colours::FG_SUBTLE.hsla())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(task_id.clone());
                cx.notify();
            }))
            .child(icon(glyph))
            .child(mark(
                "ade-history-title",
                div()
                    .flex_1()
                    .truncate()
                    .text_color(colours::FG.hsla())
                    .child(text(item.title.clone())),
            ))
            .child(
                div()
                    .max_w(px(112.))
                    .truncate()
                    .child(text(item.meta.clone())),
            );
        mark("ade-history-row", body).data("task-id", item.task_id.clone())
    }

    fn band(
        &self,
        band: &BandModel,
        slot: Option<&DropTarget>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let head = mark(
            "ade-band-head",
            div()
                .flex()
                .flex_row()
                .gap_2()
                .px_2()
                .py_1()
                .text_color(if band.today {
                    colours::ACCENT.hsla()
                } else {
                    colours::FG_MUTED.hsla()
                })
                .child(self.band_label(band, cx))
                .child(text(band.hours.clone())),
        );
        let spans: Vec<_> = band
            .spans
            .iter()
            .map(|span| {
                mark(
                    "ade-span-row",
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .px_2()
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(div().flex_1().truncate().child(text(span.title.clone())))
                        .child(text(format!("{}/{}", span.day, span.days))),
                )
                .data("task-id", span.task_id.clone())
            })
            .collect();
        let history: Vec<_> = band
            .history
            .iter()
            .map(|item| self.history_row(item, cx))
            .collect();
        let cards = self.band_cards(band, slot, cx);
        let body = div()
            .flex()
            .flex_col()
            .gap_1()
            .pb_2()
            .child(head)
            .children(history)
            .children(spans)
            .child(cards);
        let key = if band.key == LATER {
            LATER.to_string()
        } else {
            band.key.to_string()
        };
        let mut band_mark = mark("ade-day-band", body).data("ade-day", key);
        if band.today {
            band_mark = band_mark.data("today", "true");
        }
        if band.weekend {
            band_mark = band_mark.data("weekend", "true");
        }
        band_mark
    }
}

fn chip(testid: &'static str, kind: WaitKind, cx: &gpui::App) -> impl IntoElement + use<> {
    let (variant, tone) = match kind.tone() {
        WaitTone::Error => (BadgeVariant::Error, "error"),
        WaitTone::Warn => (BadgeVariant::Warn, "warn"),
        WaitTone::Info => (BadgeVariant::Info, "info"),
    };
    badge(testid)
        .variant(variant)
        .attr("kind", kind.name())
        .attr("tone", tone)
        .label(keyed(kind.label_key(), cx))
}

impl Render for PlanView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model(cx);
        let error = self
            .queries
            .as_ref()
            .and_then(|q| q.board.state(cx).error.map(ToString::to_string));
        let content = div().flex().flex_col().size_full();
        let content = match (&model, error) {
            (Some(model), _) => {
                let slot = self.drop_slot(model, cx);
                let bands = self.bands(model, slot.as_ref(), cx);
                content.child(self.toolbar(model, cx)).child(
                    div()
                        .id("ade-plan-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .flex()
                        .flex_col()
                        .px_2()
                        .children(self.plan_error(cx))
                        .child(bands)
                        .child(self.footer(model, cx)),
                )
            }
            (None, Some(error)) => content.child(mark(
                "ade-plan-error",
                div()
                    .p_2()
                    .text_color(colours::ERROR.hsla())
                    .child(text(error)),
            )),
            (None, None) => content.child(
                div()
                    .p_2()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, space::ADE_PLAN_VIEW_LOADING_LOADING, &[]))),
            ),
        };
        let content = content
            .children(self.day_off_dialog(cx))
            .on_drag_move(cx.listener(|this, event, _, cx| this.drag_over(event, cx)))
            .on_drop(cx.listener(|this, dragged, _, cx| this.drop_task(dragged, cx)));
        let mut plan = mark("ade-plan", content).scroll(&self.scroll);
        if self.drag.active(cx) {
            plan = plan.data("dragging", "true");
        }
        plan
    }
}

/// The remote's own words when it sent any.
fn remote_error_text(error: &RemoteOpError, cx: &gpui::App) -> String {
    let Some(remote) = error.remote_message.as_ref().filter(|m| !m.is_empty()) else {
        return error.message.clone();
    };
    t(
        cx,
        common::DASH_PAIR_LABEL,
        &[
            ("first", Arg::Text(error.message.clone())),
            ("second", Arg::Text(remote.clone())),
        ],
    )
}

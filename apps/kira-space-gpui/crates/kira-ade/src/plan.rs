//! The Plan: day bands of task cards, over the board and the reads around it.

mod model;

use std::collections::{HashMap, HashSet};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_ade_state::board::calendar::LATER;
use kira_ade_state::board::needs::{WaitKind, WaitTone};
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{BadgeVariant, ButtonVariant, action_button, badge};
use kira_ui::overlay::{tooltip, tooltip_card};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::{Board, ChangeRequestsResult, HistoryResult, ReposResult, SessionsResult};
use kira_wire::approvals::Item;
use kira_wire::bridge;

use self::model::{BandModel, Card, Inputs, PlanModel, more_label};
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
            let view = view.clone();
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
                .on_press(show_all(false))
        });
        div()
            .flex()
            .flex_row()
            .gap_2()
            .p_2()
            .child(load)
            .children(more)
            .children(collapse)
    }

    fn card(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let task_id = card.task_id.clone();
        let selected = self.selected.as_deref() == Some(&task_id);
        let open = self.unfolded.contains(&task_id);
        let head = {
            let task_id = task_id.clone();
            div()
                .id(SharedString::from(format!("ade-card-head-{task_id}")))
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .h(px(28.))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = Some(task_id.clone());
                    cx.notify();
                }))
                .when(!card.key.is_empty(), |head| {
                    head.child(mark(
                        "ade-task-key",
                        div()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(card.key.clone())),
                    ))
                })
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
                .when(!card.estimate.is_empty(), |head| {
                    head.child(mark(
                        "ade-card-est",
                        div().child(text(card.estimate.clone())),
                    ))
                })
        };
        let chips = card.chips.iter().enumerate().map(|(i, kind)| {
            let testid = if i == 0 {
                "ade-task-status"
            } else {
                "ade-task-status-extra"
            };
            chip(testid, *kind, cx)
        });
        let status = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .children(chips)
            .when(card.more_chips > 0, |status| {
                status.child(badge("ade-task-status-more").label(format!("+{}", card.more_chips)))
            })
            .child(mark(
                "ade-card-meta",
                div()
                    .flex_1()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(card.meta.clone())),
            ));
        let rows = card
            .rows
            .iter()
            .filter(|row| open || !row.folded)
            .map(|row| {
                mark(
                    "ade-branch-row",
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .pr_2()
                        .pl(px(8. + 12. * row.depth as f32))
                        .child(mark(
                            "ade-branch-repo",
                            div()
                                .text_color(colours::FG_MUTED.hsla())
                                .child(text(row.repo.clone())),
                        ))
                        .child(mark(
                            "ade-branch-name",
                            div().flex_1().truncate().child(text(row.name.clone())),
                        )),
                )
                .data("branch-id", row.id.clone())
            });
        let fold = (card.hidden_rows > 0).then(|| {
            let view = cx.entity();
            let task_id = task_id.clone();
            let label = if open {
                t(cx, common::ACTION_SHOW_LESS_LABEL, &[])
            } else {
                more_label(card.hidden_rows, cx)
            };
            action_button("ade-branch-fold")
                .label(label)
                .variant(ButtonVariant::Link)
                .focus_key(format!("ade-branch-fold-{task_id}"))
                .on_press(move |_, cx| {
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
            .child(mark("ade-card-head", head))
            .child(status)
            .children(rows)
            .children(fold);
        let mut card_mark = mark("ade-card", body).data("task-id", task_id.clone());
        if selected {
            card_mark = card_mark.data("selected", "true").data("current", "true");
        }
        mark("ade-task", card_mark).data("task-id", task_id)
    }

    fn band(&self, band: &BandModel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
                .child(mark(
                    "ade-band-label",
                    div().child(text(band.label.clone())),
                ))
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
            .map(|item| {
                mark(
                    "ade-history-row",
                    div()
                        .px_2()
                        .truncate()
                        .text_color(colours::FG_SUBTLE.hsla())
                        .child(text(item.title.clone())),
                )
                .data("task-id", item.task_id.clone())
            })
            .collect();
        let cards: Vec<_> = band.cards.iter().map(|card| self.card(card, cx)).collect();
        let body = div()
            .flex()
            .flex_col()
            .gap_1()
            .pb_2()
            .child(head)
            .children(history)
            .children(spans)
            .children(cards);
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
                let bands: Vec<_> = model.bands.iter().map(|band| self.band(band, cx)).collect();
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
                        .children(bands),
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
        mark("ade-plan", content).scroll(&self.scroll)
    }
}

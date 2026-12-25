//! The panel of an archived task: read-only Activity and Sessions, with Restore.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, WeakEntity, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::format::date_time;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, client::Keep, error::error_text, key::Key, query::Query};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, badge, empty_state,
};
use kira_ui::panel::{TabSpec, tabs};
use kira_ui::scale::{IconSize, Space};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{ArchivedBranch, ArchivedTask, TaskArgs};
use kira_wire::bridge;

use crate::panel::PanelTab;
use crate::plan::family::parent_chip;
use crate::plan::model::ParentLine;
use crate::plan::{PlanView, Tab, watched};

#[derive(Default)]
pub(crate) struct Archived {
    task: String,
    query: Option<(Query<ArchivedTask>, Subscription)>,
    restoring: AsyncAction,
}

impl Archived {
    fn data<'a>(&'a self, task_id: &str, cx: &'a App) -> Option<&'a ArchivedTask> {
        let data = self.query.as_ref()?.0.state(cx).data?;
        (self.task == task_id).then_some(data)
    }
}

impl PlanView {
    /// The task as archived, while its panel shows it.
    pub(crate) fn archived_task<'a>(
        &'a self,
        task_id: &str,
        cx: &'a App,
    ) -> Option<&'a ArchivedTask> {
        self.panel.archived.data(task_id, cx)
    }

    /// The branches an archived task still had.
    pub(crate) fn archived_branches(&self, task_id: &str, cx: &App) -> Vec<ArchivedBranch> {
        self.archived_task(task_id, cx).map_or_else(Vec::new, |a| {
            a.branches.iter().filter(|b| !b.removed).cloned().collect()
        })
    }

    /// The selected task when it left the board and survives in History.
    pub(crate) fn archived_id(&self, cx: &Context<Self>) -> Option<String> {
        let id = self.selected.as_ref()?;
        let history = self.queries.as_ref()?.history.state(cx).data?;
        history
            .history
            .iter()
            .any(|h| h.task_id == *id)
            .then(|| id.clone())
    }

    /// The tab an archived panel shows: it has no Main.
    fn archived_tab(&self, task_id: &str) -> PanelTab {
        match self.panel_tab(task_id) {
            PanelTab::Main => PanelTab::Activity,
            tab => tab,
        }
    }

    pub(crate) fn ensure_archived(
        &mut self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panel.archived.task != task_id {
            let args = TaskArgs {
                task_id: task_id.to_string(),
            };
            self.panel.archived = Archived {
                task: task_id.to_string(),
                query: watched!(bridge::ADE_TASK_SERVICE_ARCHIVED_TASK, &(args,), cx),
                restoring: AsyncAction::default(),
            };
        }
        let Some(task) = self.archived_task(task_id, cx).map(|a| a.task.clone()) else {
            return;
        };
        self.ensure_links(&task, true, window, cx);
        match self.archived_tab(task_id) {
            PanelTab::Activity => {
                self.keep_activity_scroll(task_id);
                self.ensure_activity(task_id, window, cx);
            }
            PanelTab::Sessions => self.ensure_sessions(task_id, window, cx),
            PanelTab::Main => {}
        }
    }

    pub(crate) fn archived_panel(
        &self,
        task_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.panel.archived.query.as_ref().map(|q| q.0.state(cx));
        let Some(archived) = self.archived_task(task_id, cx).cloned() else {
            let body = match state.and_then(|s| s.error.map(error_text)) {
                Some(error) => mark(
                    "query-error",
                    div()
                        .pad(Space::S5)
                        .child(alert(AlertVariant::Error).child(text(error))),
                )
                .into_any_element(),
                None => empty_state(t(cx, space::ADE_PLAN_VIEW_LOADING_LOADING, &[]))
                    .fill(true)
                    .into_any_element(),
            };
            return body;
        };
        let tab = self.archived_tab(task_id);
        let body = match tab {
            PanelTab::Sessions => self.sessions_tab(task_id, window, cx).into_any_element(),
            _ => self.activity_tab(task_id, window, cx),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.archived_header(&archived, cx))
            .child(self.archived_tab_row(task_id, tab, cx))
            .child(body)
            .into_any_element()
    }

    fn archived_header(
        &self,
        archived: &ArchivedTask,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let task = &archived.task;
        let title = if task.title.is_empty() {
            let history = self.queries.as_ref().and_then(|q| q.history.state(cx).data);
            history
                .and_then(|r| r.history.iter().find(|h| h.task_id == task.id))
                .map_or_else(String::new, |h| h.title.clone())
        } else {
            task.title.clone()
        };
        let mut repos: Vec<String> = Vec::new();
        for branch in archived.branches.iter().filter(|b| !b.removed) {
            let name = self.repo_name(&branch.code_repo_id, cx);
            if !repos.contains(&name) {
                repos.push(name);
            }
        }
        let at = date_time(Clock::locale(cx), archived.archived_at, &Clock::zone(cx))
            .unwrap_or_default();
        let facts = [repos.join(" · "), task.est.clone(), at]
            .into_iter()
            .filter(|fact| !fact.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let chips = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .child(badge("ade-panel-archived").label(t(cx, space::ADE_PANEL_ARCHIVED_LABEL, &[])))
            .children(
                (!task.step.is_empty())
                    .then(|| mark("ade-task-step", div().child(text(task.step.clone())))),
            )
            .children((!task.waiting_on.is_empty()).then(|| {
                mark(
                    "ade-task-waiting-on",
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(icon("watch").sized(IconSize::Sm)),
                )
            }));
        let parent = (!task.parent_id.is_empty()).then(|| ParentLine {
            id: task.parent_id.clone(),
            title: task.parent_title.clone(),
            archived: task.parent_archived,
        });
        let chips = chips.children(
            parent
                .as_ref()
                .map(|parent| parent_chip("archived", parent, false, cx)),
        );
        let muted = |line: String| div().text_color(colours::FG_MUTED.hsla()).child(text(line));
        let error = self.panel.archived.restoring.error().map(|error| {
            mark(
                "ade-archived-restore-error",
                div().child(alert(AlertVariant::Error).child(text(error.to_string()))),
            )
        });
        let head = div()
            .flex()
            .flex_col()
            .gap_by(Space::S2)
            .pad_x(Space::S5)
            .pad_y(Space::S4)
            .child(chips)
            .child(mark(
                "ade-panel-title",
                div().text_scale(TextSize::Lg).child(text(title)),
            ))
            .child(mark("ade-panel-facts", muted(facts).truncate()))
            .child(muted(t(cx, space::ADE_ARCHIVED_RESTORE_HINT, &[])))
            .children(error)
            .children(self.action_error(&task.id));
        mark("ade-panel-head", head)
    }

    fn archived_tab_row(
        &self,
        task_id: &str,
        tab: PanelTab,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let count = self
            .sessions(cx)
            .iter()
            .filter(|s| s.task_id == task_id)
            .count();
        let specs = vec![
            TabSpec::new("activity", t(cx, common::ACTIVITY_LABEL, &[]))
                .testid("ade-panel-tab-activity"),
            TabSpec::new("sessions", t(cx, space::COMMON_SESSIONS_LABEL, &[]))
                .testid("ade-panel-tab-sessions")
                .count(count),
        ];
        let selected = if tab == PanelTab::Sessions {
            "sessions"
        } else {
            "activity"
        };
        let view = cx.weak_entity();
        let picked = task_id.to_string();
        let row = tabs("ade-panel-tabs", specs, selected).on_select(move |id, _, cx| {
            let tab = if id == "sessions" {
                PanelTab::Sessions
            } else {
                PanelTab::Activity
            };
            view.update(cx, |this, cx| this.pick_tab(&picked, tab, cx))
                .ok();
        });
        let view = cx.weak_entity();
        let id = SharedString::from(task_id);
        let restore = action_button("ade-archived-restore")
            .icon("discard")
            .label(t(cx, common::ACTION_RESTORE_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .pending(self.panel.archived.restoring.pending())
            .on_press(move |_, cx| restore(&view, id.clone(), cx));
        div()
            .flex()
            .items_center()
            .pad_x(Space::S5)
            .child(div().flex_1().child(row))
            .child(restore)
    }
}

pub(crate) fn restore_call(
    task_id: &str,
    cx: &mut App,
) -> impl IntoFuture<
    Output = Result<kira_wire::adewire::Task, kira_query::client::CallError>,
    IntoFuture: 'static,
> + use<> {
    let args = TaskArgs {
        task_id: task_id.to_string(),
    };
    client::call(bridge::ADE_TASK_SERVICE_RESTORE_TASK, (args,), cx)
}

fn restore(view: &WeakEntity<PlanView>, task_id: SharedString, cx: &mut App) {
    view.update(cx, |this, cx| {
        this.panel.archived.restoring.run(
            cx,
            |this: &mut PlanView| &mut this.panel.archived.restoring,
            move |cx| {
                let call = restore_call(&task_id, cx);
                async move { call.await }
            },
            |_, this, cx| {
                this.tab = Tab::Plan;
                cx.notify();
            },
        );
        cx.notify();
    })
    .ok();
}

//! The task panel beside the Plan and Later pages: the selected task's header.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, Task, WeakEntity, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, error::error_text};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::forms::InlineEdit;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::adewire::{AttachWorktreeArgs, Board, TaskPatch, UpdateTaskArgs};
use kira_wire::bridge;

use crate::plan::PlanView;
use crate::plan::model::{Card, PlanModel};

const MIN_WIDTH: f32 = 340.;
const MIN_PAGE: f32 = 360.;
/// The list's width while none is stored.
const LIST_DEFAULT: f32 = 400.;

#[derive(Default)]
pub(crate) struct Panel {
    /// The title field, with the task it was built for.
    title: Option<(String, Entity<InlineEdit>)>,
    attach: AsyncAction,
    /// The task whose attach failed or is running.
    attaching: String,
}

fn rename(task_id: String, title: String, cx: &mut gpui::App) -> Task<Result<(), SharedString>> {
    let args = UpdateTaskArgs {
        task_id,
        patch: TaskPatch {
            title: Some(title),
            ..TaskPatch::default()
        },
    };
    let call = client::call(bridge::ADE_TASK_SERVICE_UPDATE_TASK, (args,), cx);
    cx.spawn(async move |_| {
        call.await
            .map(drop)
            .map_err(|error| SharedString::from(error_text(&error)))
    })
}

impl PlanView {
    /// Builds the title field of the selected task and keeps it on the stored title.
    pub(crate) fn ensure_panel(
        &mut self,
        model: &PlanModel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.selected_card(model) else {
            self.panel.title = None;
            return;
        };
        let task_id = card.task_id.clone();
        let placeholder = SharedString::from(card.default_title.clone());
        let Some((title, keyed)) = self.board(cx).and_then(|board| {
            let task = board.tasks.iter().find(|task| task.id == task_id)?;
            Some((task.title.clone(), task.jira.is_some()))
        }) else {
            return;
        };
        if self
            .panel
            .title
            .as_ref()
            .is_none_or(|(id, _)| *id != task_id)
        {
            let label = t(cx, common::FIELD_NAME_LABEL, &[]);
            let renamed = task_id.clone();
            let source = title.clone();
            let field = cx.new(|cx| {
                InlineEdit::new(
                    "ade-panel-title",
                    label,
                    &source,
                    move |value, _, cx| rename(renamed.clone(), value.to_string(), cx),
                    |_, _| {},
                    window,
                    cx,
                )
                .once(false)
                // A task without a Jira key needs its title.
                .allow_empty(keyed)
            });
            self.panel.title = Some((task_id, field));
        }
        if let Some((_, field)) = &self.panel.title {
            field.update(cx, |field, cx| field.sync(&title, placeholder, window, cx));
        }
    }

    fn selected_card<'a>(&self, model: &'a PlanModel) -> Option<&'a Card> {
        let selected = self.selected.as_deref()?;
        model.cards().find(|card| card.task_id == selected)
    }

    /// The page with the panel to its right, the divider writing the stored width.
    pub(crate) fn with_panel(
        &self,
        page: Div,
        model: Option<&PlanModel>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let room = f32::from(window.viewport_size().width);
        let max = (room - MIN_PAGE).max(MIN_WIDTH);
        let stored = self.layout.read(cx).layout(cx).panel.ade.width as f32;
        let width = if stored > 0. {
            stored
        } else {
            room - LIST_DEFAULT
        };
        let layout = self.layout.clone();
        let panes = vec![
            SplitPane::new(page.size_full().min_h_0()).min_size(MIN_PAGE),
            SplitPane::new(self.panel_pane(model, cx))
                .size(width.clamp(MIN_WIDTH, max))
                .range(MIN_WIDTH, max)
                .fixed()
                .divider_label(t(cx, space::ADE_PANEL_RESIZE_LABEL, &[]))
                .divider_testid("ade-panel-resize-handle"),
        ];
        let split = split_panes("ade-panel-split", gpui::Axis::Horizontal, panes).on_resize(
            move |sizes, _, cx| {
                if let Some(&size) = sizes.get(1) {
                    let width = f64::from((size + 0.01).floor());
                    layout.update(cx, |store, cx| store.set_ade_width(width, cx));
                }
            },
        );
        div().flex_1().min_h_0().child(split).into_any_element()
    }

    fn panel_pane(
        &self,
        model: Option<&PlanModel>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let card = model.and_then(|model| self.selected_card(model));
        let body = match (model, card) {
            (_, Some(card)) => self.task_header(card, cx).into_any_element(),
            (Some(_), None) => mark(
                "ade-panel-empty",
                div().size_full().child(
                    empty_state(t(cx, space::ADE_PANEL_EMPTY, &[]))
                        .description(t(cx, space::ADE_PANEL_EMPTY_HINT, &[]))
                        .icon("tasklist")
                        .fill(true),
                ),
            )
            .into_any_element(),
            (None, None) => empty_state(t(cx, space::ADE_PLAN_VIEW_LOADING_LOADING, &[]))
                .fill(true)
                .into_any_element(),
        };
        mark(
            "ade-panel",
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(colours::BG_CHROME.hsla())
                .child(body),
        )
    }

    fn task_header(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let board = self.board(cx);
        let task = board
            .as_ref()
            .and_then(|board| board.tasks.iter().find(|task| task.id == card.task_id));
        let review = task.filter(|task| task.kind == "review").map(|task| {
            let owner = if task.owner.is_empty() {
                t(cx, space::ADE_TASK_PANEL_SOMEONE_LABEL, &[])
            } else {
                task.owner.clone()
            };
            let note = t(
                cx,
                space::ADE_TASK_PANEL_REVIEW_NOTE_BODY,
                &[("owner", Arg::Text(owner))],
            );
            mark(
                "ade-panel-review-note",
                div().child(alert(AlertVariant::Info).child(text(note))),
            )
        });
        let title = self
            .panel
            .title
            .as_ref()
            .filter(|(id, _)| *id == card.task_id)
            .map(|(_, field)| field.clone());
        let head = div()
            .id("ade-panel-head-body")
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .pt_2()
            .pb_1()
            .bg(card.hue.bands().0.hsla())
            .child(self.status_cell(card, cx))
            .children(title.map(|field| div().flex().text_lg().child(field)));
        div()
            .flex()
            .flex_col()
            .child(mark("ade-panel-head", mark("ade-task-band", head)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_1()
                    .children(self.unattached(&card.task_id, board.as_ref(), cx))
                    .when_some(review, |el, note| el.child(note)),
            )
    }

    /// Worktrees found in the task's repos that may be its own; the person picks.
    fn unattached(
        &self,
        task_id: &str,
        board: Option<&Board>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let found = board
            .into_iter()
            .flat_map(|board| &board.unattached)
            .filter(|w| w.candidates.iter().any(|id| id == task_id));
        let mine = self.panel.attaching == task_id;
        let mut rows: Vec<AnyElement> = found
            .enumerate()
            .map(|(at, w)| {
                let note = t(
                    cx,
                    space::ADE_NEEDS_WHAT_WORKTREE_UNATTACHED_LABEL,
                    &[
                        ("path", Arg::Text(w.path.clone())),
                        ("branch", Arg::Text(w.branch.clone())),
                    ],
                );
                let args = AttachWorktreeArgs {
                    task_id: task_id.to_string(),
                    code_repo_id: w.code_repo_id.clone(),
                    path: w.path.clone(),
                };
                let view = cx.weak_entity();
                let attach =
                    action_button(SharedString::from(format!("ade-unattached-attach-{at}")))
                        .label(t(cx, common::ACTION_ATTACH_LABEL, &[]))
                        .variant(ButtonVariant::DialogPrimary)
                        .size(ButtonSize::Kira)
                        .disabled(mine && self.panel.attach.pending())
                        .on_press(move |_, cx| attach(&view, args.clone(), cx));
                mark(
                    "ade-unattached-row",
                    div().child(
                        alert(AlertVariant::Info).child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().flex_1().truncate().child(text(note)))
                                .child(mark("ade-unattached-attach", div().child(attach))),
                        ),
                    ),
                )
                .into_any_element()
            })
            .collect();
        if mine && let Some(error) = self.panel.attach.error() {
            rows.push(
                mark(
                    "ade-unattached-error",
                    div().child(alert(AlertVariant::Error).child(text(error.to_string()))),
                )
                .into_any_element(),
            );
        }
        rows
    }
}

fn attach(view: &WeakEntity<PlanView>, args: AttachWorktreeArgs, cx: &mut gpui::App) {
    view.update(cx, |this, cx| {
        this.panel.attaching.clone_from(&args.task_id);
        this.panel.attach.run(
            cx,
            |this: &mut PlanView| &mut this.panel.attach,
            |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ATTACH_WORKTREE, (args,), cx);
                async move { call.await }
            },
            |_, _, _| {},
        );
        cx.notify();
    })
    .ok();
}

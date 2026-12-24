//! The task panel's actions at the right end of its tab row: Start, Archive, Review code, Files
//! and More.

use gpui::{Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark;
use kira_ui::overlay::tooltip_card;
use kira_wire::adewire::{FilesWindowArgs, Task};
use kira_wire::bridge;

use crate::ops::OpKind;
use crate::plan::PlanView;
use crate::plan::menu::{branch_targets, windowed};
use crate::plan::model::Card;
use crate::plan::tip;

/// One branch a header button can act on.
struct Choice {
    branch_id: String,
    label: String,
    disabled: bool,
    hint: Option<String>,
}

type Run = fn(&mut PlanView, &str, &mut Window, &mut Context<PlanView>);

impl PlanView {
    pub(crate) fn panel_actions(
        &self,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let task = self
            .board(cx)
            .and_then(|board| board.tasks.into_iter().find(|t| t.id == card.task_id));
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .children(task.as_ref().and_then(|task| self.start_button(task, cx)))
            .child(self.archive_button(card, cx))
            .children(self.review_action(card, cx))
            .children(self.files_action(card, cx))
            .child(self.more_button(card, cx));
        mark("ade-panel-actions", row)
    }

    /// Start while the task's orchestrator is off.
    fn start_button(
        &self,
        task: &Task,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if task.orchestrator.state != "off" {
            return None;
        }
        let view = cx.entity();
        let task_id = task.id.clone();
        Some(
            action_button("ade-orchestrator-start")
                .icon("play")
                .label(t(cx, common::ACTION_START_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .tooltip(tooltip_card(t(
                    cx,
                    space::ADE_ORCHESTRATOR_START_TOOLTIP,
                    &[],
                )))
                .on_press(move |window, cx| {
                    view.update(cx, |this, cx| {
                        this.start_orchestrator(task_id.clone(), window, cx);
                    });
                }),
        )
    }

    fn archive_button(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = t(cx, space::COMMON_ARCHIVE_LABEL, &[]);
        let view = cx.entity();
        let (task_id, title) = (card.task_id.clone(), card.title.clone());
        action_button("ade-panel-archive")
            .icon("archive")
            .name(label.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(tooltip_card(label))
            .disabled(self.running(OpKind::Archive, &card.task_id))
            .on_press(move |window, cx| {
                view.update(cx, |this, cx| {
                    this.request_archive(task_id.clone(), title.clone(), true, window, cx);
                });
            })
    }

    /// Hidden while no row can be reviewed at all (every branch parked).
    fn review_action(
        &self,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let choices: Vec<Choice> = card
            .rows
            .iter()
            .filter_map(|row| {
                let (disabled, parts) = row.review.as_ref()?;
                Some(Choice {
                    branch_id: row.id.clone(),
                    label: format!("{} · {}", row.repo, row.name),
                    disabled: *disabled,
                    hint: Some(parts.iter().map(|(_, words)| words.as_str()).collect()),
                })
            })
            .collect();
        if choices.is_empty() {
            return None;
        }
        let label = t(cx, space::ADE_BOARD_TASK_MENU_REVIEW_CODE_LABEL, &[]);
        let card_tip = match card
            .rows
            .iter()
            .filter_map(|r| r.review.as_ref())
            .collect::<Vec<_>>()
        {
            one if one.len() == 1 => tip::review_card(label.clone(), one[0].1.clone()),
            _ => tooltip_card(t(cx, space::ADE_BOARD_REVIEW_CHOICE_PICK_TOOLTIP, &[])),
        };
        let disabled = choices.iter().all(|c| c.disabled);
        let header = t(cx, space::ADE_BOARD_REVIEW_CHOICE_PICK_TOOLTIP, &[]);
        let button = action_button("ade-panel-review")
            .icon("git-compare")
            .label(label)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .tooltip(card_tip)
            .disabled(disabled);
        Some(pick_button(
            button,
            "ade-review-pick-",
            header,
            choices,
            |this, branch, window, cx| this.open_review(branch, window, cx),
            cx,
        ))
    }

    /// The task Files window; one row opens at once, several ask which branch.
    fn files_action(
        &self,
        card: &Card,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if card.rows.is_empty() {
            return None;
        }
        let board = self.board(cx)?;
        let choices: Vec<Choice> = branch_targets(card, &board, cx)
            .into_iter()
            .map(|(branch_id, label)| Choice {
                branch_id,
                label,
                disabled: false,
                hint: None,
            })
            .collect();
        let button = action_button("ade-panel-files")
            .icon("list-tree")
            .label(t(cx, common::MODULE_FILES_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .tooltip(tooltip_card(t(cx, space::ADE_PANEL_FILES_TOOLTIP, &[])));
        let header = t(cx, space::ADE_FILES_PICK_TOOLTIP, &[]);
        Some(pick_button(
            button,
            "ade-files-pick-",
            header,
            choices,
            PlanView::open_files_window,
            cx,
        ))
    }

    fn open_files_window(&mut self, branch_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let args = FilesWindowArgs {
            branch_id: branch_id.to_string(),
            path: String::new(),
            line: 0,
        };
        let task_id = self.branch_facts(branch_id, cx).map(|facts| facts.0);
        let call = client::call(bridge::ADE_TASK_SERVICE_OPEN_FILES_WINDOW, (args,), cx);
        self.run_for_task(task_id, call, window.window_handle().window_id(), cx);
    }

    fn more_button(&self, card: &Card, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let task_id = card.task_id.clone();
        let label = t(cx, common::MORE_ACTIONS_TOOLTIP, &[]);
        action_button("ade-panel-more")
            .icon("ellipsis")
            .name(label.clone())
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .tooltip(tooltip_card(label))
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                view.update(cx, |this, cx| this.open_card_menu(&task_id, at, window, cx));
            })
    }
}

/// `button` running `run` on the only choice, or on the one picked from a menu under `header`.
fn pick_button(
    button: kira_ui::controls::ActionButton,
    prefix: &'static str,
    header: String,
    choices: Vec<Choice>,
    run: Run,
    cx: &mut Context<PlanView>,
) -> impl IntoElement + use<> {
    let view = cx.entity();
    button.on_press(move |window, cx| {
        if let [only] = choices.as_slice() {
            if !only.disabled {
                view.update(cx, |this, cx| run(this, &only.branch_id, window, cx));
            }
            return;
        }
        let mut items = vec![MenuItem::Label(SharedString::from(header.clone()))];
        items.extend(choices.iter().map(|choice| {
            let entry = Entry {
                id: format!("{prefix}{}", choice.branch_id).into(),
                label: choice.label.clone().into(),
                disabled: choice.disabled,
                hint: choice.hint.clone().map(Into::into),
                ..Entry::default()
            };
            let branch = choice.branch_id.clone();
            windowed(&view, entry, move |this, window, cx| {
                run(this, &branch, window, cx);
            })
        }));
        open_menu(window, window.mouse_position(), items, cx);
    })
}

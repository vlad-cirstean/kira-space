//! The task and branch pickers of a script that uses task variables.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
    px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_ui::mark::{mark, text};
use kira_ui::picker::{ComboboxLabels, PickerOption, branch_picker, combobox, picker_popover};
use kira_ui::tokens::lengths;
use kira_wire::scriptruns::{Needs, RunAde};

pub(crate) enum Pick {
    Task(String),
    Branch(String),
}

impl Pick {
    /// Takes the pick into a form; another task drops the branch chosen under the old one.
    pub(crate) fn apply(self, task_id: &mut String, branch_id: &mut String) {
        match self {
            Pick::Task(id) => {
                if *task_id != id {
                    branch_id.clear();
                }
                *task_id = id;
            }
            Pick::Branch(id) => *branch_id = id,
        }
    }
}

/// The task, and branch, a run belongs to.
pub(crate) fn ade_words(ade: &RunAde, cx: &App) -> String {
    if ade.branch_label.is_empty() {
        let task = [("task", ade.task_title.clone().into())];
        return t(cx, msg::RUN_TASK_ONLY_LABEL, &task);
    }
    t(
        cx,
        msg::RUN_TASK_ON_BRANCH_LABEL,
        &[
            ("task", ade.task_title.clone().into()),
            ("branch", ade.branch_label.clone().into()),
        ],
    )
}

type OnPick<V> = fn(&mut V, Pick, &mut Context<V>);

/// `None` when the preview needs and names nothing.
pub(crate) fn ade_fields<V: 'static>(
    needs: &Needs,
    ade: Option<&RunAde>,
    task_id: &str,
    branch_id: &str,
    on_pick: OnPick<V>,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    if needs.tasks.is_empty() && needs.branches.is_empty() && ade.is_none() {
        return None;
    }
    let labels = ComboboxLabels::new(
        t(cx, common::ACTION_SHOW_MORE_LABEL, &[]),
        t(cx, common::PICKER_CURRENT_LABEL, &[]),
    );
    let mut block = div().flex().flex_col().gap(px(lengths::S_2));
    if !needs.tasks.is_empty() {
        let chosen = needs.tasks.iter().find(|task| task.id == task_id);
        let title = chosen
            .map(|task| task.title.clone())
            .or_else(|| ade.map(|a| a.task_title.clone()))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| t(cx, msg::RUN_CHOOSE_TASK_PLACEHOLDER, &[]));
        let options = Rc::new(
            needs
                .tasks
                .iter()
                .map(|task| PickerOption::new(task.id.clone(), task.title.clone()))
                .collect::<Vec<_>>(),
        );
        let search = SharedString::from(t(cx, msg::RUN_FIND_TASK_PLACEHOLDER, &[]));
        let empty = SharedString::from(t(cx, msg::RUN_NO_TASKS_EMPTY, &[]));
        let view = cx.weak_entity();
        let labels = labels.clone();
        let picker = picker_popover("run-task", title, move |close, _, _| {
            let (close, view) = (close.clone(), view.clone());
            combobox("run-task", options.clone(), labels.clone())
                .placeholder(search.clone())
                .empty(empty.clone())
                .on_select(move |value, window, cx| {
                    close.close(window, cx);
                    let value = value.to_owned();
                    view.update(cx, |view, cx| on_pick(view, Pick::Task(value), cx))
                        .ok();
                })
                .into_any_element()
        });
        block = block.child(field(t(cx, common::TASK_LABEL, &[]), picker));
    }
    if !needs.branches.is_empty() {
        let label = needs
            .branches
            .iter()
            .find(|b| b.id == branch_id)
            .map(|b| b.label.clone())
            .unwrap_or_else(|| t(cx, common::ACTION_CHOOSE_LABEL, &[]));
        let options = Rc::new(
            needs
                .branches
                .iter()
                .map(|b| {
                    let option =
                        PickerOption::new(b.id.clone(), b.label.clone()).disabled(b.disabled);
                    if b.disabled {
                        option.detail(b.why.clone())
                    } else {
                        option
                    }
                })
                .collect::<Vec<_>>(),
        );
        let search = SharedString::from(t(cx, common::PICKER_FIND_BRANCH_PLACEHOLDER, &[]));
        let empty = SharedString::from(t(cx, common::PICKER_NO_BRANCHES_EMPTY, &[]));
        let view = cx.weak_entity();
        let picker = picker_popover("run-branch", label, move |close, _, _| {
            let (close, view) = (close.clone(), view.clone());
            branch_picker(
                "run-branch",
                options.clone(),
                SharedString::default(),
                SharedString::default(),
                labels.clone(),
            )
            .placeholder(search.clone())
            .empty(empty.clone())
            .on_select(move |value, window, cx| {
                close.close(window, cx);
                let value = value.to_owned();
                view.update(cx, |view, cx| on_pick(view, Pick::Branch(value), cx))
                    .ok();
            })
            .into_any_element()
        });
        block = block.child(field(t(cx, common::FIELD_BRANCH_LABEL, &[]), picker));
    }
    if let Some(ade) = ade {
        let words = ade_words(ade, cx);
        block = block.child(mark("run-ade-context", div().child(text(words))));
    }
    Some(mark("run-ade", block).into_any_element())
}

fn field(label: String, control: impl gpui::IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(lengths::S_1))
        .child(text(label))
        .child(control)
}

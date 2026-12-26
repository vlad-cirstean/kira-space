//! What the git dialogs share.

use std::rc::Rc;

use gpui::SharedString;
use gpui::{App, Context, EventEmitter, Task, Window};
use kira_core::dialogs::confirm::Tone;
use kira_core::text::picker_labels;
use kira_core::text::t;
use kira_core::view::dialog_host::{guarded, primary_button};
use kira_git_state::Done;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::forms::{FormCheckbox, form_checkbox};
use kira_ui::overlay::dialog::Dialog;
use kira_ui::picker::{Combobox, PickerOption, branch_picker};
use kira_wire::gitsession::OpResult;

use crate::repo_settings::Closed;

/// Hands `put` the answer of a preview, unless `count` has moved on from `asked` by then.
pub(crate) fn keep_latest<V: 'static, T: 'static, E: 'static>(
    task: Task<Result<T, E>>,
    asked: u64,
    count: fn(&V) -> u64,
    put: fn(&mut V, Option<T>),
    cx: &mut Context<V>,
) {
    cx.spawn(async move |this, cx| {
        let answer = task.await.ok();
        this.update(cx, |this, cx| {
            // A slow answer to older fields says nothing about these.
            if count(this) == asked {
                put(this, answer);
                cx.notify();
            }
        })
        .ok();
    })
    .detach();
}

/// Closes the dialog once `done` says the operation went through; a failed one keeps it, and what
/// was typed.
pub(crate) fn close_on_success<V: EventEmitter<Closed>>(done: Done<OpResult>, cx: &mut Context<V>) {
    cx.spawn(async move |this, cx| {
        if done.recv().await.is_ok_and(|result| result.ok) {
            this.update(cx, |_, cx| cx.emit(Closed)).ok();
        }
    })
    .detach();
}

/// Closing `dialog`, or discarding its input, emits [`Closed`].
pub(crate) fn closable<V: EventEmitter<Closed>>(dialog: Dialog, cx: &mut Context<V>) -> Dialog {
    guarded(dialog, |_, _, cx| cx.emit(Closed), cx)
}

/// `surface` with its one primary button. The caller [`submits`] it with the same `run`, which
/// checks readiness itself.
///
/// [`submits`]: kira_core::view::dialog_host::submits
pub(crate) fn submit_footer<V: 'static>(
    surface: Dialog,
    (testid, label, tone): (&'static str, String, Tone),
    ready: bool,
    run: fn(&mut V, &mut Window, &mut Context<V>),
    cx: &Context<V>,
) -> Dialog {
    let view = cx.weak_entity();
    surface.footer(
        primary_button(testid, label, tone)
            .disabled(!ready)
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| run(view, window, cx)).ok();
            }),
    )
}

/// A checkbox over a flag of the view.
pub(crate) fn flag_box<V: 'static>(
    id: &'static str,
    label: String,
    checked: bool,
    set: fn(&mut V, bool),
    cx: &Context<V>,
) -> FormCheckbox {
    let view = cx.weak_entity();
    form_checkbox(id, label)
        .field_label()
        .checked(checked)
        .on_change(move |checked, _, cx| {
            view.update(cx, |view, cx| {
                set(view, checked);
                cx.notify();
            })
            .ok();
        })
}

/// Branch comboboxes over `options`, with the shared texts.
pub(crate) fn branch_choices(
    options: Rc<Vec<PickerOption>>,
    cx: &App,
) -> impl Fn(&'static str) -> Combobox + 'static {
    let say = |message| SharedString::from(t(cx, message, &[]));
    let local = say(common::MODULE_BRANCHES_LABEL);
    let remote = say(git::PICKER_REMOTE_BRANCHES_LABEL);
    let search = say(common::PICKER_FIND_BRANCH_PLACEHOLDER);
    let empty = say(common::PICKER_NO_BRANCHES_EMPTY);
    let labels = picker_labels(cx);
    move |testid| {
        branch_picker(
            testid,
            options.clone(),
            local.clone(),
            remote.clone(),
            labels.clone(),
        )
        .placeholder(search.clone())
        .empty(empty.clone())
    }
}

//! The view that replaces a window that could not start: what failed and what to do about it.

use std::rc::Rc;

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div, px,
};
use kira_i18n::messages::catalog::{backend, common, space, workbench};
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::mark::mark;
use kira_ui::tokens::lengths;

use crate::text::t;

type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// The boot failure of `product`, with `message` as its cause. `retry` runs the boot again.
pub fn boot_failure(
    product: &str,
    message: impl Into<SharedString>,
    retry: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let button = action_button("boot-failure-retry")
        .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
        .icon("refresh");
    failure(product, message.into(), button, Rc::new(retry), cx)
}

/// The failure of an app that cannot start at all: the only thing left is to quit.
pub fn launch_failure(
    product: &str,
    message: impl Into<SharedString>,
    quit: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let label = t(cx, backend::MENU_QUIT_LABEL, &[("appName", product.into())]);
    let button = action_button("boot-failure-quit").label(label);
    failure(product, message.into(), button, Rc::new(quit), cx)
}

/// Whether to make a new storage key, the old one being gone. `later` is the safe answer.
pub fn new_key_question(
    create: impl Fn(&mut Window, &mut App) + 'static,
    later: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let create = action_button("new-key-create")
        .label(t(cx, space::NEW_KEY_CREATE_LABEL, &[]))
        .size(ButtonSize::default())
        .on_press(create);
    let later = action_button("new-key-later")
        .label(t(cx, common::ACTION_NOT_NOW_LABEL, &[]))
        .variant(ButtonVariant::DialogPrimary)
        .size(ButtonSize::default())
        .on_press(later);
    notice(
        "new-key",
        t(cx, space::NEW_KEY_QUESTION_TITLE, &[]),
        t(cx, space::NEW_KEY_QUESTION_BODY, &[]),
        div()
            .flex()
            .gap(px(lengths::S_2))
            .child(
                div()
                    .debug_selector(|| "new-key-create".into())
                    .child(create),
            )
            .child(div().debug_selector(|| "new-key-later".into()).child(later)),
    )
}

fn failure(
    product: &str,
    message: SharedString,
    button: ActionButton,
    press: Press,
    cx: &App,
) -> impl IntoElement {
    let title = t(
        cx,
        workbench::BOOT_FAILURE_TITLE,
        &[("product", product.into())],
    );
    let button = button
        .variant(ButtonVariant::DialogPrimary)
        .size(ButtonSize::default())
        .on_press(move |window, cx| press(window, cx));
    notice("boot-failure", title, message, button)
}

/// A window's whole content when it has one thing to say and what to do about it.
fn notice(
    testid: &'static str,
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    actions: impl IntoElement,
) -> impl IntoElement {
    mark(
        testid,
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(lengths::S_4))
            .child(
                empty_state(title)
                    .icon("warning")
                    .description(message)
                    .child(actions),
            ),
    )
}

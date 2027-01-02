//! The view that replaces a window that could not start: what failed and what to do about it.

use gpui::{
    App, ClipboardItem, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};
use kira_i18n::messages::catalog::{backend, common, space, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::mark::mark;
use kira_ui::tokens::lengths;

use crate::text::t;
use crate::view::PRODUCT;

/// The boot failure of `product`, with `message` as its cause. `retry` runs the boot again.
pub fn boot_failure(
    product: &str,
    message: impl Into<SharedString>,
    retry: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let button = action_button("boot-failure-retry")
        .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
        .icon("refresh")
        .variant(ButtonVariant::DialogPrimary)
        .size(ButtonSize::default())
        .on_press(retry);
    let title = t(
        cx,
        workbench::BOOT_FAILURE_TITLE,
        &[("product", product.into())],
    );
    notice("boot-failure", title, message.into(), button)
}

/// An app that cannot start, or can no longer run, in words for the person.
#[derive(Clone, Debug)]
pub struct LaunchNotice {
    pub title: SharedString,
    pub body: SharedString,
    /// What "Copy Details" puts on the clipboard.
    pub details: SharedString,
}

/// The failure of such an app: its details can be copied, and then the only thing left is to quit.
pub fn launch_failure<Q: Fn(&mut Window, &mut App) + 'static>(
    notice_of: &LaunchNotice,
    quit: Q,
    cx: &App,
) -> impl IntoElement + use<Q> {
    let details = notice_of.details.clone();
    let copy = action_button("boot-failure-copy")
        .label(t(cx, workbench::OP_LOG_COPY_DETAILS_LABEL, &[]))
        .size(ButtonSize::default())
        .on_press(move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(details.to_string()));
        });
    let ok = action_button("boot-failure-quit")
        .label(t(
            cx,
            backend::MENU_QUIT_LABEL,
            &[("appName", PRODUCT.into())],
        ))
        .variant(ButtonVariant::DialogPrimary)
        .size(ButtonSize::default())
        .on_press(quit);
    notice(
        "boot-failure",
        notice_of.title.clone(),
        notice_of.body.clone(),
        div()
            .flex()
            .gap(px(lengths::S_2))
            .child(
                div()
                    .debug_selector(|| "boot-failure-copy".into())
                    .child(copy),
            )
            .child(
                div()
                    .debug_selector(|| "boot-failure-quit".into())
                    .child(ok),
            ),
    )
}

/// What shows while the app takes long to open its data. There is nothing to press.
pub fn preparing(cx: &App) -> impl IntoElement {
    notice(
        "preparing",
        t(cx, workbench::BOOT_FAILURE_PREPARING_TITLE, &[]),
        "",
        div(),
    )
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, IntoElement, Modifiers, Render, TestAppContext, Window};

    use super::{LaunchNotice, launch_failure};

    struct Failed {
        left: Rc<Cell<bool>>,
    }

    impl Render for Failed {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let notice = LaunchNotice {
                title: "Kira Space couldn't update its database.".into(),
                body: "Free some space.".into(),
                details: "Step: upgrade\n\nFull error:\ndisk full".into(),
            };
            let left = self.left.clone();
            launch_failure(&notice, move |_, _| left.set(true), cx)
        }
    }

    #[gpui::test]
    fn copies_the_details_and_leaves(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::clock::Clock::install_fixed(0, cx);
            kira_ui::theme::apply(cx);
        });
        let left = Rc::new(Cell::new(false));
        let flag = left.clone();
        let (_, cx) = cx.add_window_view(|_, _| Failed { left: flag });
        cx.run_until_parked();
        let mut press = |testid| {
            let bounds = cx.debug_bounds(testid).unwrap();
            cx.simulate_click(bounds.center(), Modifiers::none());
        };
        press("boot-failure-copy");
        press("boot-failure-quit");
        assert!(left.get());
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(
            copied.as_deref(),
            Some("Step: upgrade\n\nFull error:\ndisk full")
        );
    }
}

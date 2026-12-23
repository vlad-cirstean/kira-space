//! The view that replaces a window that could not start: what failed and a Retry.

use std::rc::Rc;

use gpui::{App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px};
use kira_i18n::messages::catalog::{common, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::mark::mark;
use kira_ui::tokens::lengths;

use crate::text::t;

type Retry = Rc<dyn Fn(&mut Window, &mut App)>;

/// The boot failure of `product`, with `message` as its cause. `retry` runs the boot again.
pub fn boot_failure(
    product: &str,
    message: impl Into<SharedString>,
    retry: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let title = t(
        cx,
        workbench::BOOT_FAILURE_TITLE,
        &[("product", product.into())],
    );
    let label = t(cx, common::ACTION_RETRY_LABEL, &[]);
    let retry: Retry = Rc::new(retry);
    mark(
        "boot-failure",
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
                    .child(
                        action_button("boot-failure-retry")
                            .label(label)
                            .icon("refresh")
                            .variant(ButtonVariant::DialogPrimary)
                            .size(ButtonSize::default())
                            .on_press(move |window, cx| retry(window, cx)),
                    ),
            ),
    )
}

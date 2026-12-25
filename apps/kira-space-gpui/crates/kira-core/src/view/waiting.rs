//! The count of items queued behind a prompt.

use gpui::{App, IntoElement, ParentElement as _, Styled as _, div};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::common;
use kira_ui::mark::{mark, text};

use crate::text::t;

/// A dialog footer's "N more waiting", taking the space left of the buttons.
pub fn waiting_footer(testid: &'static str, count: impl Into<Arg>, cx: &App) -> impl IntoElement {
    let words = t(cx, common::MORE_WAITING_STATUS, &[("count", count.into())]);
    mark(
        testid,
        div().flex_1().min_w_0().truncate().child(text(words)),
    )
}

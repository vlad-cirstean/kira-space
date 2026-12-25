//! The footer line of a prompt that has others queued behind it.

use gpui::{App, IntoElement, ParentElement as _, Styled as _, div};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::common;
use kira_ui::mark::{mark, text};

use crate::text::t;

pub fn more_waiting(testid: &'static str, count: impl Into<Arg>, cx: &App) -> impl IntoElement {
    let words = t(cx, common::MORE_WAITING_STATUS, &[("count", count.into())]);
    mark(
        testid,
        div().flex_1().min_w_0().truncate().child(text(words)),
    )
}

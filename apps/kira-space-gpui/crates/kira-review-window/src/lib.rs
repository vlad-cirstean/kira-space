//! The windows of one task branch: its review and its files.

mod files;
mod queries;
mod review;

use gpui::{AnyView, App, AppContext as _, Window};
use kira_core::slices::{Slice, SliceWindow};
use kira_core::windows::WindowRole;

pub struct ReviewWindowSlice;

impl Slice for ReviewWindowSlice {
    fn name(&self) -> &'static str {
        "review-window"
    }

    fn window_content(
        &self,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyView> {
        match win.role(cx) {
            WindowRole::AdeReview => Some(
                cx.new(|cx| review::ReviewWindow::new(win, window, cx))
                    .into(),
            ),
            WindowRole::TaskFiles => {
                Some(cx.new(|cx| files::FilesWindow::new(win, window, cx)).into())
            }
            _ => None,
        }
    }
}

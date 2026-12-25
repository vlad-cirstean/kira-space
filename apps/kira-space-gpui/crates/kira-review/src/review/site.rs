//! The branch a review window reviews, so a diff tab drawn there can post on its change request.

use std::collections::HashMap;

use gpui::{App, BorrowAppContext as _, Global, WeakEntity};
use kira_git_state::review_request::ReviewRequest;

#[derive(Clone)]
pub struct WindowReview {
    pub code_repo_id: String,
    pub branch_id: String,
    pub branch: String,
    pub requests: WeakEntity<ReviewRequest>,
}

#[derive(Default)]
struct Reviews(HashMap<String, WindowReview>);

impl Global for Reviews {}

/// Replaces what the window `window_key` reviews.
pub fn set_window_review(window_key: &str, review: WindowReview, cx: &mut App) {
    if !cx.has_global::<Reviews>() {
        cx.set_global(Reviews::default());
    }
    cx.update_global::<Reviews, _>(|reviews, _| {
        reviews.0.insert(window_key.to_owned(), review);
    });
}

/// Forgets what a closed window reviewed.
pub fn clear_window_review(window_key: &str, cx: &mut App) {
    if cx.has_global::<Reviews>() {
        cx.update_global::<Reviews, _>(|reviews, _| {
            reviews.0.remove(window_key);
        });
    }
}

pub fn window_review(window_key: &str, cx: &App) -> Option<WindowReview> {
    cx.try_global::<Reviews>()?.0.get(window_key).cloned()
}

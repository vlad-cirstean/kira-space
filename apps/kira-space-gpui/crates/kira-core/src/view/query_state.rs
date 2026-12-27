//! [`kira_ui::controls::query_view`] with the app's words and the backend's verdict on Retry.

use gpui::{App, SharedString, Window};
use kira_backend::CallError;
use kira_i18n::messages::catalog::common;
use kira_query::error::{error_text, is_retryable};
use kira_ui::controls::{QueryLabels, QueryView, query_view};
pub use kira_ui::controls::{QueryState, QueryVariant};

use crate::text::t;

pub fn query_state(variant: QueryVariant, state: QueryState, cx: &App) -> QueryView {
    let word = |message| SharedString::from(t(cx, message, &[]));
    query_view(
        variant,
        state,
        QueryLabels {
            loading: word(common::STATE_LOADING_LOADING),
            failed: word(common::STATE_LOAD_FAILED_TITLE),
            retry: word(common::ACTION_RETRY_LABEL),
        },
    )
}

/// A failed read, with Retry only for an error another try can get past.
pub fn query_failed(
    error: &CallError,
    retry: impl Fn(&mut Window, &mut App) + 'static,
) -> QueryState {
    QueryState::Failed {
        message: error_text(error).into(),
        retry: is_retryable(error).then(|| std::rc::Rc::new(retry) as kira_ui::controls::Press),
    }
}

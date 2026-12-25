//! What a read shows before it has rows: loading, failed or empty, the web's `QueryState`.

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, div, px};
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{
    ButtonVariant, InlineKind, Press, action_button, empty_state, inline_state,
};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;

use crate::text::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryVariant {
    /// Centred in the space the rows would take.
    Pane,
    /// One line in the flow.
    Inline,
}

pub enum QueryState {
    Loading,
    Failed {
        message: String,
        /// Draws the Retry button.
        retry: Option<Press>,
    },
    Empty {
        glyph: &'static str,
        title: String,
        hint: Option<String>,
        testid: &'static str,
    },
}

fn retry_button(retry: Press, cx: &App) -> impl gpui::IntoElement {
    action_button("query-retry")
        .icon("refresh")
        .label(t(cx, common::ACTION_RETRY_LABEL, &[]))
        .variant(ButtonVariant::Toolbar)
        .on_press(move |window, cx| retry(window, cx))
}

// The empty states key their spinner delay by caller, so each use site keeps its own.
#[track_caller]
pub fn query_state(variant: QueryVariant, state: QueryState, cx: &App) -> AnyElement {
    match (variant, state) {
        (QueryVariant::Pane, QueryState::Loading) => {
            let state = empty_state(t(cx, common::STATE_LOADING_LOADING, &[]))
                .loading(true)
                .fill(true)
                .testid("query-loading");
            div().size_full().child(state).into_any_element()
        }
        (QueryVariant::Pane, QueryState::Failed { message, retry }) => {
            let mut state = empty_state(t(cx, common::STATE_LOAD_FAILED_TITLE, &[]))
                .icon("warning")
                .description(message)
                .fill(true);
            if let Some(retry) = retry {
                state = state.child(retry_button(retry, cx));
            }
            mark("query-error", div().size_full().child(state)).into_any_element()
        }
        (
            QueryVariant::Pane,
            QueryState::Empty {
                glyph,
                title,
                hint,
                testid,
            },
        ) => {
            let mut state = empty_state(title).icon(glyph).fill(true);
            if let Some(hint) = hint {
                state = state.description(hint);
            }
            mark(testid, div().size_full().child(state)).into_any_element()
        }
        (QueryVariant::Inline, QueryState::Loading) => inline_state(InlineKind::Loading)
            .marked("query-loading")
            .child(text(t(cx, common::STATE_LOADING_LOADING, &[])))
            .into_any_element(),
        (QueryVariant::Inline, QueryState::Failed { message, retry }) => {
            let line = inline_state(InlineKind::Error)
                .marked("query-error")
                .child(text(message));
            let Some(retry) = retry else {
                return line.into_any_element();
            };
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(px(lengths::S_4))
                .child(line)
                .child(retry_button(retry, cx))
                .into_any_element()
        }
        (QueryVariant::Inline, QueryState::Empty { title, testid, .. }) => {
            mark(testid, inline_state(InlineKind::Empty).child(text(title))).into_any_element()
        }
    }
}

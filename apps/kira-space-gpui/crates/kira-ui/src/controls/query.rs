//! What a read shows before it has rows: loading, failed or empty, the web's `QueryState`. The
//! words come from the caller; `kira_core::view::query_state` fills them in.

use gpui::{AnyElement, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, px};

use super::button::{ButtonVariant, action_button};
use super::press::Press;
use super::surface::{InlineKind, empty_state, inline_state};
use crate::mark::text;
use crate::tokens::lengths;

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
        message: SharedString,
        /// Draws the Retry button; `None` for an error that cannot succeed.
        retry: Option<Press>,
    },
    Empty {
        glyph: &'static str,
        title: SharedString,
        /// Under the title of a pane, after the words of a line. A line has no glyph.
        hint: Option<SharedString>,
        testid: &'static str,
    },
}

/// The words of the states that have their own.
pub struct QueryLabels {
    pub loading: SharedString,
    pub failed: SharedString,
    pub retry: SharedString,
}

pub struct QueryView {
    variant: QueryVariant,
    state: QueryState,
    labels: QueryLabels,
    error_label: Option<SharedString>,
    error_testid: &'static str,
    retry_testid: &'static str,
    action: Option<AnyElement>,
}

pub fn query_view(variant: QueryVariant, state: QueryState, labels: QueryLabels) -> QueryView {
    QueryView {
        variant,
        state,
        labels,
        error_label: None,
        error_testid: "query-error",
        retry_testid: "query-retry",
        action: None,
    }
}

impl QueryView {
    #[must_use]
    pub fn loading_label(mut self, label: impl Into<SharedString>) -> Self {
        self.labels.loading = label.into();
        self
    }

    /// Said instead of the error's own message.
    #[must_use]
    pub fn error_label(mut self, label: impl Into<SharedString>) -> Self {
        self.error_label = Some(label.into());
        self
    }

    /// The mark of the failed state; `query-error` without one.
    #[must_use]
    pub fn error_testid(mut self, testid: &'static str) -> Self {
        self.error_testid = testid;
        self
    }

    /// The retry button's test id; `query-retry` without one.
    #[must_use]
    pub fn retry_testid(mut self, testid: &'static str) -> Self {
        self.retry_testid = testid;
        self
    }

    /// What the empty state offers, as a button that adds the first row.
    #[must_use]
    pub fn action(mut self, action: impl gpui::IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    // The empty states key their spinner delay by caller, so each use site keeps its own.
    #[track_caller]
    pub fn element(self) -> AnyElement {
        let labels = self.labels;
        let retry_testid = self.retry_testid;
        let retry_button = |retry: Press| {
            action_button(retry_testid)
                .icon("refresh")
                .label(labels.retry.clone())
                .variant(ButtonVariant::Toolbar)
                .on_press(move |window, cx| retry(window, cx))
        };
        match (self.variant, self.state) {
            (QueryVariant::Pane, QueryState::Loading) => {
                let state = empty_state(labels.loading.clone())
                    .loading(true)
                    .fill(true)
                    .testid("query-loading");
                div().size_full().child(state).into_any_element()
            }
            (QueryVariant::Pane, QueryState::Failed { message, retry }) => {
                let mut state = empty_state(labels.failed.clone())
                    .icon("warning")
                    .description(self.error_label.unwrap_or(message))
                    .fill(true)
                    .testid(self.error_testid);
                if let Some(retry) = retry {
                    state = state.child(retry_button(retry));
                }
                div().size_full().child(state).into_any_element()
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
                let mut state = empty_state(title).icon(glyph).fill(true).testid(testid);
                if let Some(hint) = hint {
                    state = state.description(hint);
                }
                if let Some(action) = self.action {
                    state = state.child(action);
                }
                div().size_full().child(state).into_any_element()
            }
            (QueryVariant::Inline, QueryState::Loading) => inline_state(InlineKind::Loading)
                .marked("query-loading")
                .child(text(labels.loading.clone()))
                .into_any_element(),
            (QueryVariant::Inline, QueryState::Failed { message, retry }) => {
                let line = inline_state(InlineKind::Error)
                    .marked(self.error_testid)
                    .child(text(self.error_label.unwrap_or(message)));
                beside(line, retry.map(retry_button).map(|b| b.into_any_element()))
            }
            (
                QueryVariant::Inline,
                QueryState::Empty {
                    title,
                    hint,
                    testid,
                    ..
                },
            ) => {
                let line = inline_state(InlineKind::Empty)
                    .marked(testid)
                    .child(text(title))
                    .children(hint.map(text));
                beside(line, self.action)
            }
        }
    }
}

/// A line with its control, or the line alone.
fn beside(line: impl gpui::IntoElement, control: Option<AnyElement>) -> AnyElement {
    let Some(control) = control else {
        return line.into_any_element();
    };
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(lengths::S_4))
        .child(line)
        .child(control)
        .into_any_element()
}

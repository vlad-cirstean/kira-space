//! What both protocols' requests share around one send: its flight, and the fields' table setup.

use std::rc::Rc;

use gpui::{App, SharedString, Task};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::CallError;
use kira_query::error::{error_text, has_code};
use kira_ui::forms::{FieldTableSpec, SuggestSource};

use super::{Extra, FieldSource, Shared, SharedScope};

const CANCELLED_CODE: &str = "E_CANCELLED";

/// A view's one send at a time.
#[derive(Default)]
pub(crate) struct Flight {
    pub running: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    /// Held while the send runs: dropping it abandons the steps before the call leaves.
    pub task: Option<Task<()>>,
}

impl Flight {
    /// Stops the run: `sent` is the backend's op once it was told of one, and that call reports the
    /// cancel. Answers whether the view changed now.
    pub(crate) fn stop(&mut self, sent: Option<&str>, cx: &mut App) -> bool {
        if !self.running {
            return false;
        }
        if let Some(op) = sent {
            kira_studio::data::cancel(op, cx);
            return false;
        }
        self.task = None;
        self.running = false;
        self.cancelled = true;
        true
    }

    /// The tab has no call in the backend any more.
    pub(crate) fn landed(&mut self, tab_id: &str, cx: &mut App) {
        cx.default_global::<Shared>().running.remove(tab_id);
        self.running = false;
    }

    /// Takes a failed call; `false` when it only reports a cancel.
    pub(crate) fn failed(&mut self, error: &CallError) -> bool {
        if has_code(error, CANCELLED_CODE) {
            self.cancelled = true;
            return false;
        }
        self.error = Some(error_text(error));
        true
    }

    /// Whether a stream's own error code is a cancel.
    pub(crate) fn is_cancel(code: &str) -> bool {
        code == CANCELLED_CODE
    }
}

/// A key and value table whose cells offer the request's variables.
pub(crate) fn field_spec(prefix: &'static str, scope: &SharedScope, cx: &App) -> FieldTableSpec {
    let say = |m| SharedString::from(t(cx, m, &[]));
    let key = say(common::FIELD_KEY_LABEL);
    let value = say(common::FIELD_VALUE_LABEL);
    let description = say(common::FIELD_DESCRIPTION_LABEL);
    let variables = || {
        let scope = scope.clone();
        Rc::new(move |_: &_| -> Rc<dyn SuggestSource> {
            Rc::new(FieldSource {
                scope: scope.clone(),
                extra: Extra::None,
            })
        })
    };
    FieldTableSpec {
        prefix: prefix.into(),
        container_testid: format!("{prefix}s-table").into(),
        name_label: key.clone(),
        value_label: value.clone(),
        description_label: description.clone(),
        name_placeholder: key,
        value_placeholder: value,
        description_placeholder: description,
        enabled_name: say(studio::KEY_VALUE_ENABLED_ARIA),
        remove_name: say(common::ACTION_REMOVE_LABEL),
        name_source: Some(variables()),
        value_source: Some(variables()),
        ..FieldTableSpec::default()
    }
}

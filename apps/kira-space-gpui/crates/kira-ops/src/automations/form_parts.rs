//! Rows the run file's tabs are built from.

use gpui::{AnyElement, Context, IntoElement, SharedString};
use kira_core::view::choice::view_checkbox;
use kira_ui::forms::field_error;
use kira_ui::forms::{BoxHost, Boxes};

use super::file_dialog::FileDialog;

impl BoxHost for FileDialog {
    fn boxes(&mut self) -> &mut Boxes<Self> {
        &mut self.boxes
    }
}

impl FileDialog {
    /// A checkbox that writes its new state.
    pub(super) fn check(
        testid: impl Into<SharedString>,
        label: impl Into<SharedString>,
        checked: bool,
        disabled: bool,
        set: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        view_checkbox(testid, label, checked, cx, move |this, checked, _, cx| {
            set(this, checked, cx);
        })
        .field_label()
        .disabled(disabled)
        .into_any_element()
    }
}

pub(crate) fn error_line(testid: impl Into<SharedString>, words: String) -> AnyElement {
    field_error(testid, words).into_any_element()
}

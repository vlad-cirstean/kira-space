//! Rows the run file's tabs are built from.

use gpui::ParentElement as _;
use gpui::{AnyElement, App, Context, IntoElement, SharedString, div};
use kira_ui::forms::{BoxHost, Boxes, error_text, form_checkbox};
use kira_ui::mark::mark;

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
        let weak = cx.weak_entity();
        form_checkbox(testid, label)
            .field_label()
            .checked(checked)
            .disabled(disabled)
            .on_change(move |checked, _, cx: &mut App| {
                weak.update(cx, |this, cx| set(this, checked, cx)).ok();
            })
            .into_any_element()
    }
}

pub(crate) fn error_line(testid: impl Into<SharedString>, words: String) -> AnyElement {
    mark(testid, div().children(error_text([words]))).into_any_element()
}

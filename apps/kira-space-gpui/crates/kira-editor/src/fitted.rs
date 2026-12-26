//! A read-only editor as tall as its text, for a box that scrolls as a whole.

use gpui::{
    AnyElement, App, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Window, div, px, relative,
};
use gpui_component::ActiveTheme as _;
use kira_ui::mark::mark;

use crate::{Editor, EditorLanguage, EditorOptions, Tints};

/// An editor row's height, as a share of the code font size.
const ROW: f32 = kira_ui::scale::FITTED_LINE;
/// Kept clear on the sizing text's right for the editor's margin, so it wraps no later
/// than the editor does.
const SIZER_INSET: f32 = kira_ui::scale::FITTED_PAD_RIGHT;
/// The editor's own left padding at its smallest size, taken back so text starts at the edge.
const EDITOR_INSET: f32 = kira_ui::tokens::lengths::S_2;
/// A read-only editor as tall as its text laid out at the dialog's width, so no line is below the
/// box's edge.
pub struct FittedCode {
    testid: SharedString,
    editor: Entity<Editor>,
    value: SharedString,
}

impl FittedCode {
    pub fn new(
        testid: impl Into<SharedString>,
        language: EditorLanguage,
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let options = EditorOptions {
            language,
            label: label.into(),
            readonly: true,
            flush: true,
            wrap: crate::Wrap::On,
            fixed_font: false,
            auto_close: false,
        };
        let value: SharedString = value.into();
        let editor = Editor::new(options, value.clone(), window, cx);
        editor.update(cx, |editor, cx| editor.hide_line_numbers(window, cx));
        Self {
            testid: testid.into(),
            editor,
            value,
        }
    }

    pub fn set_tints(&self, tints: Tints, cx: &mut App) {
        self.editor
            .update(cx, |editor, cx| editor.set_tints(tints, cx));
    }

    pub fn element(&self, cx: &App) -> AnyElement {
        // The text area measures with this run, and the sizer lays the text out; neither is drawn.
        kira_ui::mark::painted(&"0".repeat(4096));
        kira_ui::mark::painted(&self.value);
        let sizer = div()
            .invisible()
            .pr(px(SIZER_INSET))
            .font_family(kira_ui::controls::DATA_FONT)
            .text_size(cx.theme().mono_font_size)
            .line_height(relative(ROW))
            .child(self.value.clone());
        let editor = div()
            .absolute()
            .inset_0()
            .left(px(-EDITOR_INSET))
            .child(self.editor.clone());
        let frame = div().relative().flex_none().child(sizer).child(editor);
        mark(self.testid.clone(), frame).into_any_element()
    }
}

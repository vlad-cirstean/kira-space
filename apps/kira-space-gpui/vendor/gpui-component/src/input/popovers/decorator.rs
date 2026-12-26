use std::rc::Rc;

use gpui::{HighlightStyle, AnyElement, App, Global, Pixels, SharedString};
use lsp_types::CompletionItemKind;

/// A part of an input popover the crate draws itself.
pub enum PopoverPart {
    CompletionMenu,
    CompletionRow {
        label: SharedString,
        detail: Option<SharedString>,
        selected: bool,
    },
    Hover {
        text: SharedString,
    },
}

type Decorator = Rc<dyn Fn(PopoverPart, AnyElement) -> AnyElement>;

struct PopoverDecorator(Decorator);

impl Global for PopoverDecorator {}

/// Lets the app wrap each popover part, for example to give it a test mark.
pub fn set_popover_decorator(
    cx: &mut App,
    decorator: Rc<dyn Fn(PopoverPart, AnyElement) -> AnyElement>,
) {
    cx.set_global(PopoverDecorator(decorator));
}

pub(crate) fn decorate(
    part: impl FnOnce() -> PopoverPart,
    element: AnyElement,
    cx: &App,
) -> AnyElement {
    match cx.try_global::<PopoverDecorator>() {
        Some(held) => (held.0)(part(), element),
        None => element,
    }
}

/// The look of an editor-like completion menu: a set width, rows of one height with no gap
/// between them, a glyph before each label, and how the typed characters read in it. The caret's
/// popups then stand against their line, not a gap below it.
#[derive(Clone, Copy)]
pub struct CompletionLook {
    pub width: Pixels,
    pub row_height: Pixels,
    /// Rows shown before the list scrolls.
    pub rows: usize,
    pub icon: fn(Option<CompletionItemKind>) -> AnyElement,
    pub matched: HighlightStyle,
}

impl Global for CompletionLook {}

/// Draws the completion menu to `look`; without one the drawing is upstream's.
pub fn set_completion_look(cx: &mut App, look: CompletionLook) {
    cx.set_global(look);
}

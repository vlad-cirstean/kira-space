//! Marks: what a UI spec reads from a drawn element. A view gives a test id and plain `data-*`
//! values; role, label, value, state, text and colour come from the element itself.
//!
//! Without the `record` feature `mark` and `text` compile to the element alone.

#[cfg(feature = "record")]
mod element;
#[cfg(feature = "record")]
pub mod record;
#[cfg(feature = "record")]
mod text;

use std::ops::Range;

use gpui::{FocusHandle, HighlightStyle, IntoElement, ScrollHandle, SharedString, StyledText};

#[cfg(feature = "record")]
pub use record::frame;

/// What only a widget of this crate may state, each value from the field that drives the widget.
#[derive(Default)]
pub(crate) struct Widget {
    pub(crate) disabled: bool,
    pub(crate) role: Option<gpui::Role>,
    pub(crate) label: Option<SharedString>,
    pub(crate) value: Option<SharedString>,
    pub(crate) placeholder: Option<SharedString>,
}

/// A marked element, not yet built.
pub struct Mark<E> {
    testid: SharedString,
    data: Vec<(SharedString, SharedString)>,
    focus: Option<FocusHandle>,
    scroll: Option<ScrollHandle>,
    widget: Widget,
    element: E,
}

/// Marks `element` with the test id a spec finds it by.
pub fn mark<E: IntoElement>(testid: impl Into<SharedString>, element: E) -> Mark<E> {
    Mark {
        testid: testid.into(),
        data: Vec::new(),
        focus: None,
        scroll: None,
        widget: Widget::default(),
        element,
    }
}

impl<E> Mark<E> {
    /// Adds `data-<name>`. State that a spec reads from the element itself is refused.
    #[must_use]
    pub fn data(mut self, name: &str, value: impl Into<SharedString>) -> Self {
        assert!(
            name != "state" && !name.starts_with("aria") && !name.starts_with("data-"),
            "mark: data-{name} is read from the element, not given"
        );
        self.data.push((name.to_owned().into(), value.into()));
        self
    }

    /// The handle the element tracks, so a spec can tell whether it has the focus.
    #[must_use]
    pub fn focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// The handle the element scrolls with, so a spec can read its position and content size.
    #[must_use]
    pub fn scroll(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    pub(crate) fn widget(mut self, widget: Widget) -> Self {
        self.widget = widget;
        self
    }
}

/// Text a spec can read: the string, its box and the run colours of the layout that paints it.
pub fn text(content: impl Into<SharedString>) -> Text {
    Text {
        content: content.into(),
        highlights: Vec::new(),
    }
}

pub struct Text {
    content: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

impl Text {
    /// Styles byte ranges, as `StyledText::with_highlights`: sorted and without overlap.
    #[must_use]
    pub fn highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        self.highlights = highlights.into_iter().collect();
        self
    }

    fn styled(&self) -> StyledText {
        StyledText::new(self.content.clone()).with_highlights(self.highlights.clone())
    }
}

#[cfg(not(feature = "record"))]
impl<E: IntoElement> IntoElement for Mark<E> {
    type Element = E::Element;

    fn into_element(self) -> Self::Element {
        // Named so that no field counts as unread in this build.
        let Mark {
            testid,
            data,
            focus,
            scroll,
            widget:
                Widget {
                    disabled,
                    role,
                    label,
                    value,
                    placeholder,
                },
            element,
        } = self;
        let _ = (testid, data, focus, scroll);
        let _ = (disabled, role, label, value, placeholder);
        element.into_element()
    }
}

#[cfg(not(feature = "record"))]
impl IntoElement for Text {
    type Element = StyledText;

    fn into_element(self) -> Self::Element {
        self.styled()
    }
}

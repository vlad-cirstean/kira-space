//! Marks: what a UI spec reads from a drawn element. A view gives a test id and plain `data-*`
//! values; role, label, value, state, text and colour come from the element itself.
//!
//! Without the `record` feature `mark` and `text` compile to the element alone.

#[cfg(feature = "record")]
mod element;
#[cfg(feature = "record")]
mod fade;
#[cfg(feature = "record")]
mod field;
#[cfg(feature = "record")]
mod probe;
#[cfg(feature = "record")]
pub mod record;
#[cfg(feature = "record")]
mod text;

use std::ops::Range;

use crate::controls::DATA_FONT;

use gpui::{
    FocusHandle, HighlightStyle, IntoElement, ListState, ScrollHandle, SharedString, StyledText,
};

#[cfg(feature = "record")]
pub use record::frame;

/// Whether this build records marks: a view that draws boxes only for specs asks first.
pub const RECORDING: bool = cfg!(feature = "record");

/// The text colour of such a box: a canvas paints what it says.
pub fn unseen() -> gpui::Hsla {
    gpui::transparent_black()
}

/// States a run a canvas paints, whose line a mark carries, so it is not reported as text no spec
/// can read.
pub fn painted(run: &str) {
    #[cfg(feature = "record")]
    record::note(run);
    #[cfg(not(feature = "record"))]
    let _ = run;
}

/// A child for an element drawn clear until `group` is hovered, so that a look run leaves it out.
pub(crate) fn clear_probe(group: SharedString) -> Option<gpui::AnyElement> {
    #[cfg(feature = "record")]
    return Some(probe::clear(group));
    #[cfg(not(feature = "record"))]
    {
        let _ = group;
        None
    }
}

/// A child that hides the mark around its parent while the pointer is off `group`.
pub(crate) fn hidden_probe(group: SharedString) -> Option<gpui::AnyElement> {
    #[cfg(feature = "record")]
    return Some(probe::hidden(group));
    #[cfg(not(feature = "record"))]
    {
        let _ = group;
        None
    }
}

/// Records the value or placeholder `state`'s input paints, for the look compare. Goes after the
/// input, inside its box.
pub fn field_text<M: gpui_base::input::InputModeKind>(
    state: &gpui::Entity<gpui_base::input::InputBaseState<M>>,
) -> gpui::AnyElement {
    #[cfg(feature = "record")]
    return field::field_text(state);
    #[cfg(not(feature = "record"))]
    {
        let _ = state;
        gpui::Empty.into_any_element()
    }
}

/// What only a widget of this crate may state, each value from the field that drives the widget.
#[derive(Default)]
pub(crate) struct Widget {
    pub(crate) disabled: bool,
    pub(crate) role: Option<gpui::Role>,
    pub(crate) label: Option<SharedString>,
    pub(crate) value: Option<SharedString>,
    pub(crate) placeholder: Option<SharedString>,
    pub(crate) checked: Option<gpui::Toggled>,
    pub(crate) level: Option<usize>,
}

/// A marked element, not yet built.
pub struct Mark<E> {
    testid: SharedString,
    data: Vec<(SharedString, SharedString)>,
    focus: Option<FocusHandle>,
    scroll: Option<ScrollHandle>,
    scrolled: Option<[f64; 4]>,
    list: Option<ListState>,
    widget: Widget,
    alpha: f32,
    element: E,
}

/// Marks `element` with the test id a spec finds it by.
pub fn mark<E: IntoElement>(testid: impl Into<SharedString>, element: E) -> Mark<E> {
    Mark {
        testid: testid.into(),
        data: Vec::new(),
        focus: None,
        scroll: None,
        scrolled: None,
        list: None,
        widget: Widget::default(),
        alpha: 1.0,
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

    /// [`Mark::focus`] for a row of a list with one tab stop, which `focus` carries.
    #[must_use]
    pub fn roving(self, focus: &FocusHandle) -> Self {
        let stop = if focus.tab_stop { "0" } else { "-1" };
        self.focus(focus).data("tabindex", stop)
    }

    /// The alpha `element` draws itself at, for a mark around a faded element: a mark reads
    /// the fades of its ancestors only.
    #[must_use]
    pub fn alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha;
        self
    }

    /// The handle the element scrolls with, so a spec can read its position and content size.
    #[must_use]
    pub fn scroll(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// The scroll position and content size of an element that scrolls without a
    /// `ScrollHandle`, in its own pixels.
    #[must_use]
    pub fn scroll_at(mut self, left: f64, top: f64, width: f64, height: f64) -> Self {
        self.scrolled = Some([left, top, width, height]);
        self
    }

    /// The list the element scrolls with. It is read at paint, once this frame has laid the list
    /// out; values read at render are the last frame's.
    #[must_use]
    pub fn scroll_list(mut self, list: &ListState) -> Self {
        self.list = Some(list.clone());
        self
    }

    /// Text drawn in place of an input that a spec fills: the role and value of one.
    #[must_use]
    pub fn text_input(mut self, value: impl Into<SharedString>) -> Self {
        self.widget.role = Some(gpui::Role::TextInput);
        self.widget.value = Some(value.into());
        self
    }

    /// The widget's variant (`data-variant`).
    #[must_use]
    pub fn variant(self, variant: impl Into<SharedString>) -> Self {
        self.data("variant", variant)
    }

    /// A `data-*` value that is `"true"` or `"false"`.
    #[must_use]
    pub fn flag(self, name: &str, on: bool) -> Self {
        self.data(name, if on { "true" } else { "false" })
    }

    /// Data text, which the web draws in `.font-data`.
    #[must_use]
    pub fn font_data(self) -> Self {
        self.data("class", "font-data")
    }

    /// A heading of `level` (1 to 6): `getByRole('heading', { level })`.
    #[must_use]
    pub fn heading(mut self, level: usize) -> Self {
        self.widget.role = Some(gpui::Role::Heading);
        self.widget.level = Some(level);
        self
    }

    /// A box drawn that no press changes, as a document's task list shows one.
    #[must_use]
    pub fn readonly_checkbox(mut self, checked: bool) -> Self {
        self.widget.role = Some(gpui::Role::CheckBox);
        self.widget.checked = Some(checked.into());
        self.widget.disabled = true;
        self
    }

    /// An image named `label`: `getByRole('img', { name })`.
    #[must_use]
    pub fn image(self, label: impl Into<SharedString>) -> Self {
        self.role(gpui::Role::Image, label)
    }

    /// A `role` named `label`, for an element no widget of this crate stands for.
    #[must_use]
    pub fn role(mut self, role: gpui::Role, label: impl Into<SharedString>) -> Self {
        self.widget.role = Some(role);
        self.widget.label = Some(label.into());
        self
    }

    pub(crate) fn widget(mut self, widget: Widget) -> Self {
        self.widget = widget;
        self
    }
}

/// The boolean state attributes a spec reads (`data-selected="true"`), one method each.
macro_rules! flags {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {
        impl<E> Mark<E> {
            $(
                $(#[$doc])*
                #[must_use]
                pub fn $name(self, on: bool) -> Self {
                    self.flag(stringify!($name), on)
                }
            )+
        }
    };
}

flags!(
    selected, masked, indicator, active, focused, solid, stale, dragging, dashed, spinning,
    visible, fk,
);

impl<E> Mark<E> {
    /// `data-highlighted=""` on the row a key moved to; absent otherwise.
    #[must_use]
    pub fn highlighted(self, on: bool) -> Self {
        if on {
            self.data("highlighted", "")
        } else {
            self
        }
    }
}

/// What a pending grid cell or row waits for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pending {
    Edit,
    Delete,
}

impl<E> Mark<E> {
    #[must_use]
    pub fn pending(self, pending: Pending) -> Self {
        self.data(
            "pending",
            match pending {
                Pending::Edit => "edit",
                Pending::Delete => "delete",
            },
        )
    }

    /// The test id of the option the arrows are on (`aria-activedescendant`).
    #[must_use]
    pub fn active_descendant(self, testid: &str) -> Self {
        self.data("activedescendant", testid.to_owned())
    }

    /// Status tone: `ok`, `err`, `warn`, `info`, `none`, or a `text-*` tone name.
    #[must_use]
    pub fn tone(self, tone: &str) -> Self {
        self.data("tone", tone.to_owned())
    }

    #[must_use]
    pub fn kind(self, kind: &str) -> Self {
        self.data("kind", kind.to_owned())
    }

    #[must_use]
    pub fn pane(self, pane: &str) -> Self {
        self.data("pane", pane.to_owned())
    }

    /// Diff layout or line: `side-by-side`, `inline`; `insert`, `delete`.
    #[must_use]
    pub fn layout(self, layout: &str) -> Self {
        self.data("layout", layout.to_owned())
    }

    #[must_use]
    pub fn diff(self, diff: &str) -> Self {
        self.data("diff", diff.to_owned())
    }

    /// Settings navigation depth, or a count read next to a label.
    #[must_use]
    pub fn depth(self, depth: usize) -> Self {
        self.data("depth", depth.to_string())
    }
}

impl<E: gpui::Styled> Mark<E> {
    /// States the left padding the element is styled with, for `toHaveCSS('padding-left')`. Call
    /// it once the element is styled.
    #[must_use]
    pub fn padded(mut self) -> Self {
        let left = self.element.style().padding.left;
        if let Some(gpui::DefiniteLength::Absolute(gpui::AbsoluteLength::Pixels(left))) = left {
            return self.data("padding-left", format!("{}px", f32::from(left)));
        }
        self
    }
}

/// Text a spec can read: the string, its box and the run colours of the layout that paints it.
pub fn text(content: impl Into<SharedString>) -> Text {
    Text {
        content: content.into(),
        highlights: Vec::new(),
        data: Vec::new(),
        marked_ranges: Vec::new(),
        caps: false,
        anywhere: false,
        #[cfg(feature = "record")]
        selectable: None,
    }
}

/// [`text`] that may break between any two characters, as `word-break: break-all` shows it: an
/// address would else break after its slashes. Not for text a reader copies or highlights, as the
/// drawn string holds break points.
pub fn break_anywhere(content: impl Into<SharedString>) -> Text {
    Text {
        anywhere: true,
        ..text(content)
    }
}

/// [`text`] the pointer can select and copy, as a browser lets every text be.
#[cfg(feature = "record")]
pub fn selectable(id: impl Into<gpui::ElementId>, content: impl Into<SharedString>) -> Text {
    Text {
        selectable: Some(id.into()),
        ..text(content)
    }
}

/// [`text`] the pointer can select and copy, as a browser lets every text be.
#[cfg(not(feature = "record"))]
pub fn selectable(
    id: impl Into<gpui::ElementId>,
    content: impl Into<SharedString>,
) -> gpui_base::SelectableText {
    gpui_base::SelectableText::new(id, content)
}

/// [`text`] drawn in capitals, as `text-transform: uppercase` shows it; a spec reads the string as
/// given.
pub fn caps(content: impl Into<SharedString>) -> Text {
    Text {
        caps: true,
        ..text(content)
    }
}

pub struct Text {
    content: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// The test id of a mark stated over each of these byte ranges.
    marked_ranges: Vec<(&'static str, Vec<Range<usize>>)>,
    caps: bool,
    anywhere: bool,
    /// Byte ranges drawn in the data font.
    data: Vec<Range<usize>>,
    #[cfg(feature = "record")]
    selectable: Option<gpui::ElementId>,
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

    /// Draws these byte ranges in the data font: sorted and without overlap. Replaces
    /// `highlights`: a font changes only where a run starts, and those are what cut the runs.
    #[must_use]
    pub fn data_ranges(mut self, ranges: impl IntoIterator<Item = Range<usize>>) -> Self {
        self.data = ranges.into_iter().collect();
        let cuts = self.data.iter().cloned();
        self.highlights = cuts.map(|r| (r, HighlightStyle::default())).collect();
        self
    }

    /// States each highlighted range as its own mark, as a web `<mark>` is.
    #[must_use]
    pub fn mark_highlights(self, testid: &'static str) -> Self {
        let ranges = self.highlights.iter().map(|(r, _)| r.clone()).collect();
        self.mark_ranges(testid, ranges)
    }

    /// As [`Self::mark_highlights`], over these ranges alone; call it after `highlights`. Each call
    /// adds its own set.
    #[must_use]
    pub fn mark_ranges(mut self, testid: &'static str, ranges: Vec<Range<usize>>) -> Self {
        self.marked_ranges.push((testid, ranges));
        self
    }

    /// The string the glyphs are shaped from.
    fn drawn(&self) -> SharedString {
        if self.caps {
            self.content.to_uppercase().into()
        } else if self.anywhere {
            let mut out = String::with_capacity(self.content.len() * 4);
            for (at, c) in self.content.char_indices() {
                if at > 0 {
                    // Zero width space: a break point that draws nothing.
                    out.push('\u{200b}');
                }
                out.push(c);
            }
            out.into()
        } else {
            self.content.clone()
        }
    }

    /// The same glyphs as an element that states nothing to a spec, to measure the text by.
    pub(crate) fn styled(&self) -> StyledText {
        let shown = self.drawn();
        let data = self.data.iter().map(|r| (r.clone(), DATA_FONT.into()));
        StyledText::new(shown)
            .with_highlights(self.highlights.clone())
            .with_font_family_overrides(data)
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
            scrolled,
            list,
            widget:
                Widget {
                    disabled,
                    role,
                    label,
                    value,
                    placeholder,
                    checked,
                    level,
                },
            alpha,
            element,
        } = self;
        let _ = (testid, data, focus, scroll, scrolled, list, alpha);
        let _ = (disabled, role, label, value, placeholder, checked, level);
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

//! Layout, text and focus styling from the tokens, and the one place opacity is set.

use std::cell::Cell;

use gpui::{
    App, Div, FocusHandle, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::controls::DATA_FONT;
use crate::mark::{mark, text, unseen};
use crate::scale::{Height, Radius, Space, Width};
use crate::tokens::{colours, lengths};

/// Row density of the Appearance setting.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    /// A single-line row.
    pub fn row_height(self) -> Pixels {
        match self {
            Self::Comfortable => px(lengths::ROW_HEIGHT),
            Self::Compact => px(lengths::H_SM),
        }
    }

    /// A two-line row.
    pub fn double_row_height(self) -> Pixels {
        self.row_height() + px(DOUBLE_EXTRA)
    }
}

const DOUBLE_EXTRA: f32 = 16.0;

/// The line of a single-line editor and of a text area, at the default font size.
pub(crate) const EDITOR_LINE: f32 = 16.0;

/// [`EDITOR_LINE`] at the Appearance font size.
pub(crate) fn editor_line() -> f32 {
    EDITOR_LINE * font_size() / lengths::FONT_SIZE
}

thread_local! {
    /// gpui renders on one thread, and each gpui test has its own.
    static FONT_SIZE: Cell<f32> = const { Cell::new(lengths::FONT_SIZE) };
}

/// The Appearance font size, `--kira-font-size`.
pub fn font_size() -> f32 {
    FONT_SIZE.get()
}

/// Written only by [`crate::theme`], which also re-themes and redraws.
pub(crate) fn set_font_size(size: f32) -> bool {
    FONT_SIZE.replace(size).to_bits() != size.to_bits()
}

/// The type scale: `--kira-t-*`. All but `Xl` follow the Appearance font size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextSize {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

impl TextSize {
    pub fn size(self) -> Pixels {
        let at_default = match self {
            Self::Xs => lengths::T_XS,
            Self::Sm => lengths::T_SM,
            Self::Md => lengths::T_MD,
            Self::Lg => lengths::T_LG,
            Self::Xl => return px(lengths::T_XL),
        };
        px(at_default + font_size() - lengths::FONT_SIZE)
    }
}

/// How an element keeps one line: cut with an ellipsis at the end, the start or the middle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Truncate {
    End,
    Start,
    Middle,
}

/// Token-backed styling for any styled element.
pub trait KiraStyle: Styled + Sized {
    fn text_scale(self, size: TextSize) -> Self {
        self.text_size(size.size())
    }

    /// One line, clipped at the box edge with an ellipsis. `min_w_0` lets a flex child shrink
    /// below its text.
    fn truncated(self, at: Truncate) -> Self {
        let el = self.min_w_0().whitespace_nowrap().overflow_hidden();
        match at {
            Truncate::End => el.text_ellipsis(),
            Truncate::Start => el.text_ellipsis_start(),
            Truncate::Middle => el.text_ellipsis_middle(),
        }
    }

    fn control_height(self) -> Self {
        self.h(px(lengths::CONTROL_H))
    }

    fn control_height_lg(self) -> Self {
        self.h(px(lengths::CONTROL_H_LG))
    }

    fn radius_sm(self) -> Self {
        self.rounded(px(lengths::RADIUS_SM))
    }

    fn radius(self) -> Self {
        self.rounded(px(lengths::RADIUS))
    }

    fn edge(self) -> Self {
        self.border_color(colours::BORDER.hsla())
    }

    /// The padding, gap and size of the row that heads a list section.
    fn section_head(self) -> Self {
        self.px(Space::S4.px())
            .py(Space::S2.px())
            .gap(Space::S3.px())
            .text_scale(TextSize::Sm)
    }

    /// The weight of a label or a title that leads its block.
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }

    /// The weight of a value that must stand out from its line.
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }

    /// The weight of the head row of a Markdown table.
    fn bold(self) -> Self {
        self.font_weight(FontWeight::BOLD)
    }

    /// The font of a value that came from data: code, ids, paths, commands.
    fn font_data(self) -> Self {
        self.font_family(DATA_FONT)
    }

    /// The UI font, for a control inside a data cell.
    fn font_ui(self) -> Self {
        self.font_family(crate::theme::UI_FONT)
    }

    /// A one-pixel border all round: `border`.
    fn framed(self) -> Self {
        self.border_1()
    }

    /// A two-pixel border all round: `border-2`.
    fn framed_thick(self) -> Self {
        self.border_2()
    }

    /// One-pixel rules on one side: `border-t`, `border-b`, `border-l`, `border-r`.
    fn rule_top(self) -> Self {
        self.border_t_1()
    }

    fn rule_bottom(self) -> Self {
        self.border_b_1()
    }

    fn rule_left(self) -> Self {
        self.border_l_1()
    }

    fn rule_right(self) -> Self {
        self.border_r_1()
    }

    fn pad(self, space: Space) -> Self {
        self.p(space.px())
    }

    fn pad_x(self, space: Space) -> Self {
        self.px(space.px())
    }

    fn pad_y(self, space: Space) -> Self {
        self.py(space.px())
    }

    fn gap_by(self, space: Space) -> Self {
        self.gap(space.px())
    }

    fn tall(self, height: Height) -> Self {
        self.h(height.px())
    }

    fn wide(self, width: Width) -> Self {
        self.w(width.px())
    }

    fn min_wide(self, width: Width) -> Self {
        self.min_w(width.px())
    }

    fn max_wide(self, width: Width) -> Self {
        self.max_w(width.px())
    }

    /// A box as wide as it is high.
    fn square(self, side: Height) -> Self {
        self.size(side.px())
    }

    fn round(self, radius: Radius) -> Self {
        self.rounded(radius.px())
    }
}

impl<T: Styled + Sized> KiraStyle for T {}

/// The keyboard focus ring of an element that tracks a focus handle.
pub trait FocusRing: StatefulInteractiveElement + Styled + Sized {
    fn focus_ring(self) -> Self {
        self.focus_visible(|style| style.border_color(colours::FOCUS.hsla()).border_1())
    }
}

impl<T: StatefulInteractiveElement + Styled + Sized> FocusRing for T {}

/// An element clear until the pointer is over `group`. It stays laid out and recorded, unlike an
/// `invisible` one, so specs find it as they do the web's.
pub fn revealed<E>(element: E, group: impl Into<SharedString>) -> E
where
    E: Styled + InteractiveElement + ParentElement,
{
    let group = group.into();
    element
        .children(crate::mark::clear_probe(group.clone()))
        .opacity(0.0)
        .group_hover(group, |style| style.opacity(1.0))
}

/// The hover fill of a pressable row that is no list, tree or table row.
pub fn row_hover<E: InteractiveElement>(element: E) -> E {
    element.hover(|style| style.bg(colours::BG_INPUT.hsla()))
}

/// The fill of a pressable row that holds the focus, for a list that shows it so instead of a ring.
pub fn row_focus_fill<E: InteractiveElement>(element: E) -> E {
    element.focus(|style| style.bg(colours::SELECT.hsla()))
}

/// Actions shown while the pointer is over `group`, keyboard focus is inside `within` or `pinned`
/// holds them open: the web `hidden group-hover:flex`. Unlike [`revealed`], a spec finds them
/// hidden otherwise. They are marked `testid`, which carries that state.
#[derive(IntoElement)]
pub struct HoverActions {
    testid: &'static str,
    element: Div,
    group: SharedString,
    within: FocusHandle,
    pinned: bool,
}

pub fn hover_actions(
    testid: &'static str,
    element: Div,
    group: impl Into<SharedString>,
    within: &FocusHandle,
    pinned: bool,
) -> HoverActions {
    HoverActions {
        testid,
        element,
        group: group.into(),
        within: within.clone(),
        pinned,
    }
}

impl RenderOnce for HoverActions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = window.last_input_was_keyboard() && self.within.contains_focused(window, cx);
        if self.pinned || focused {
            return mark(self.testid, self.element);
        }
        let group = self.group;
        let element = self
            .element
            .children(crate::mark::hidden_probe(group.clone()))
            .opacity(0.0)
            .group_hover(group, |style| style.opacity(1.0));
        mark(self.testid, element)
    }
}

/// An element drawn at `alpha`. The one opacity seam: a parent's opacity does not reach a colour
/// the test host records, so the mark layer learns it from here.
pub struct Faded<E> {
    pub(crate) element: E,
    pub(crate) alpha: f32,
}

/// `element` laid out and recorded but not drawn, for text a spec reads and another layer paints.
/// Unlike [`faded`], its recorded colours keep their alpha.
pub fn unpainted<E: Styled>(element: E) -> E {
    element.opacity(0.)
}

pub fn faded<E: Styled>(element: E, alpha: f32) -> Faded<E> {
    Faded {
        element: element.opacity(alpha),
        alpha,
    }
}

#[cfg(not(feature = "record"))]
impl<E: gpui::IntoElement> gpui::IntoElement for Faded<E> {
    type Element = E::Element;

    fn into_element(self) -> Self::Element {
        let _ = self.alpha;
        self.element.into_element()
    }
}

/// `--kira-search-match`, a colour-mix the token generator skips: the warn colour at 25%.
pub fn search_match() -> gpui::Hsla {
    gpui::Hsla {
        a: 0.25,
        ..colours::WARN.hsla()
    }
}

/// `value` as the web's `white-space: nowrap` shows it. A line break would draw a second line even
/// in a truncated box.
pub fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text for specs and screen readers that draws nothing, the web `sr-only`. A zero-sized box would
/// instead wrap it one letter per line over its neighbours.
pub fn sr_only(content: impl Into<SharedString>) -> Div {
    div()
        .absolute()
        .size(px(1.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(unseen())
        .child(text(content))
}

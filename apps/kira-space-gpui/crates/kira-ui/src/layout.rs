//! Flex rows and columns with a gap from the scale, and the separator of a toolbar.

use gpui::prelude::FluentBuilder as _;
use gpui::{Div, IntoElement, Styled as _, div, px};
use gpui_component::{h_flex, v_flex};

use crate::controls::tint;
use crate::mark::mark;
use crate::scale::{HAIRLINE, Height, Space};
use crate::style::KiraStyle as _;
use crate::tokens::colours;

/// A row of centred children.
pub fn row(gap: Space) -> Div {
    h_flex().gap_by(gap)
}

/// A column.
pub fn column(gap: Space) -> Div {
    v_flex().gap_by(gap)
}

/// A content box that takes the free space and may shrink below its content.
pub fn grow() -> Div {
    div().flex_1().min_w_0()
}

/// Takes the free space of a row or column; it holds nothing.
pub fn spacer() -> Div {
    div().flex_1()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Separator {
    /// The gap alone splits the groups.
    #[default]
    Gap,
    /// A muted rule, where a gap does not.
    Rule,
}

/// The break between two groups of a toolbar.
pub fn separator(kind: Separator) -> impl IntoElement {
    mark(
        "toolbar-separator",
        div()
            .flex_none()
            .mx(Space::S1.px())
            .w(px(HAIRLINE))
            .tall(Height::Inline)
            .when(kind == Separator::Rule, |el| {
                el.bg(tint(colours::FG_SUBTLE, 0.5))
            }),
    )
}

//! Flex rows and columns with a gap from the scale, and the separator of a toolbar.

use std::f32::consts::SQRT_2;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Div, ElementId, Fill, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div, fill, pattern_slash, px, relative,
};
use gpui_component::{h_flex, v_flex};

use crate::controls::tint;
use crate::mark::mark;
use crate::scale::{
    BODY_LINE, ELBOW_H, ELBOW_LINE, ELBOW_OUT, HAIRLINE, HATCH_GAP, HATCH_LINE, Height, Radius,
    Space, TITLEBAR_INSET_LEFT,
};
use crate::style::{Density, KiraStyle as _};
use crate::tokens::{Colour, colours};

/// A row of centred children.
pub fn row(gap: Space) -> Div {
    h_flex().gap_by(gap)
}

/// A two-line row of a list in a dialog, the web's `double` row: at least one row high.
pub fn dialog_row(gap: Space, density: Density) -> Div {
    row(gap)
        .min_h(density.row_height())
        .pad_y(Space::S2)
        .pr(Space::S3.px())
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

/// The left and bottom edge that ties a child row to the one above, just over its top; the caller
/// sets the side it hangs on.
pub fn elbow(width: f32) -> Div {
    div()
        .absolute()
        .top(px(-ELBOW_OUT))
        .w(px(width))
        .h(px(ELBOW_H))
        .border_l(px(ELBOW_LINE))
        .border_b(px(ELBOW_LINE))
        .rounded_bl(Radius::Sm.px())
        .border_color(colours::BORDER.hsla())
}

/// `child` filling its positioned parent, ringed while `ringed`: a row whose card is open. The ring
/// lies over `child`, so its bounds stay the parent's.
pub fn ring_over(ringed: bool, child: impl IntoElement) -> Div {
    let ring = || {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .border(px(HAIRLINE))
            .rounded(Radius::Sm.px())
            .border_color(colours::SELECT_EDGE.hsla())
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(child)
        .children(ringed.then(ring))
}

/// The fill a [`pane_root`] stands on.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Ground {
    #[default]
    Base,
    Chrome,
    Elevated,
}

/// The root of a view: a column that fills its pane, on a ground colour. The view adds its key
/// context and focus.
pub fn pane_root(ground: Ground) -> Div {
    let fill = match ground {
        Ground::Base => colours::BG,
        Ground::Chrome => colours::BG_CHROME,
        Ground::Elevated => colours::BG_ELEVATED,
    };
    column(Space::S0).size_full().bg(fill.hsla())
}

/// The side of a [`ruled`] column or a [`ruled_row`] that carries its hairline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Top,
    Right,
    Bottom,
}

/// A column set off from its neighbour by a hairline on one side, over an optional fill.
pub fn ruled(side: Side, gap: Space, fill: impl Into<Option<Hsla>>) -> Div {
    hairline(column(gap), side, fill.into())
}

/// [`ruled`] as a row of centred children.
pub fn ruled_row(side: Side, gap: Space, fill: impl Into<Option<Hsla>>) -> Div {
    hairline(row(gap), side, fill.into())
}

/// A focusable cell in a grid of rows: a rule on its right, the accent edge when keys reach it.
/// The host handles its keys and, on a click, its focus.
pub fn focus_cell(
    id: impl Into<ElementId>,
    focus: &FocusHandle,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .track_focus(focus)
        .flex()
        .flex_1()
        .items_center()
        .h_full()
        .min_w_0()
        .px(Space::S4.px())
        .border_r(px(HAIRLINE))
        .edge()
        .focus_visible(|s| s.border(px(HAIRLINE)).border_color(colours::ACCENT.hsla()))
        .on_click(on_click)
}

fn hairline(body: Div, side: Side, fill: Option<Hsla>) -> Div {
    body.map(|el| match side {
        Side::Top => el.border_t(px(HAIRLINE)),
        Side::Right => el.border_r(px(HAIRLINE)),
        Side::Bottom => el.border_b(px(HAIRLINE)),
    })
    .edge()
    .when_some(fill, |el, fill| el.bg(fill))
}

/// The band a window draws as its title bar, clear of the traffic lights.
pub fn title_band() -> Div {
    window_band(true)
}

/// [`title_band`] that may leave its fill to the box behind it.
pub fn window_band(filled: bool) -> Div {
    row(Space::S0)
        .tall(Height::TitleBar)
        .pl(px(TITLEBAR_INSET_LEFT))
        .when(filled, |el| el.bg(colours::BG_CHROME.hsla()))
}

/// `body` on a fill of its own, such as the band of a coloured record.
pub fn backed(fill: Colour, body: impl IntoElement) -> Div {
    div().bg(fill.hsla()).child(body)
}

/// A column of pieces that came from data.
pub fn data_column(gap: Space) -> Div {
    column(gap).font_data()
}

/// A box that sets the web's body line height for every size inside it.
pub fn body_box() -> Div {
    div().line_height(relative(BODY_LINE))
}

/// A line of pieces that came from data.
pub fn data_line(gap: Space) -> Div {
    row(gap).min_w_0().font_data()
}

/// A rounded upright bar, such as the rail beside a day; the caller places it.
pub fn rail_bar(width: f32, fill: impl Into<Fill>) -> Div {
    div().w(px(width)).rounded_full().bg(fill)
}

/// A hairline over the rest of a row, after the words that head it.
pub fn rule_line(fill: impl Into<Fill>) -> Div {
    div().h_px().flex_1().bg(fill)
}

/// The dashed outline where a dragged card would land.
pub fn drop_slot(height: f32) -> Div {
    div()
        .h(px(height))
        .round(Radius::Sm)
        .framed()
        .border_dashed()
        .border_color(colours::ACCENT.hsla())
}

/// The diagonal stripes of a day off, under its parent's other children: the web's 135 degree
/// `repeating-linear-gradient`. The parent is relative.
pub fn hatch(colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            // The shader takes device pixels along the diagonal.
            let device = window.scale_factor() * SQRT_2;
            let stripes = pattern_slash(colour, HATCH_LINE * device, HATCH_GAP * device);
            window.paint_quad(fill(bounds, stripes).corner_radii(Radius::Md.px()));
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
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

//! The handle on a column's right edge or a row's lower edge: a drag, or arrow keys while it holds
//! the focus.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Axis, Div, ElementId, Empty, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::mark::mark;
use crate::scale::Space;
use crate::tokens::colours;

/// A key on a grip: the two arrows of its axis, then the keys that take a bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GripKey {
    /// Left, or Up on a row's grip.
    Back,
    /// Right, or Down on a row's grip.
    On,
    Home,
    End,
}

/// A double click on a grip puts its split or column back.
pub fn on_reset(
    grip: Stateful<Div>,
    reset: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    grip.on_click(move |event, window, cx| {
        if event.click_count() == 2 {
            reset(window, cx);
        }
    })
}

/// A grip on a `relative` cell or row, named `label`. A drag carries `drag` to the host's
/// `on_drag_move`. Arrows, Home and End reach `on_key`; the host owns the step and the bounds.
/// `focus` needs `tab_stop(true)`.
///
/// `axis` is the one a drag moves along: [`Axis::Horizontal`] sits on a column head's right edge
/// and takes Left and Right, [`Axis::Vertical`] on a row's lower edge and takes Up and Down.
///
/// Grey under the pointer, a step lighter while dragged, as the web's handle.
pub fn resize_grip<T: Clone + 'static>(
    axis: Axis,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    drag: T,
    on_key: impl Fn(GripKey, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let fill = drag_fill(focus);
    line_grip(axis, id, label, focus, drag, on_key)
        .hover(|style| style.bg(colours::RESIZE_HOVER.hsla()))
        .active(|style| style.bg(colours::RESIZE_ACTIVE.hsla()))
        .child(fill)
}

/// The drag paint over its parent, for the grip that holds the focus. A drag ends the hover and
/// active styles, and the pointer need not stay on the grip.
pub fn drag_fill(focus: &FocusHandle) -> impl IntoElement + use<> {
    DragFill(focus.clone())
}

#[derive(IntoElement)]
struct DragFill(FocusHandle);

impl RenderOnce for DragFill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dragged = cx.has_active_drag() && self.0.is_focused(window);
        div().absolute().inset_0().when(dragged, |fill| {
            let paint = div().size_full().bg(colours::RESIZE_ACTIVE.hsla());
            fill.child(mark("resize-grip-drag", paint))
        })
    }
}

/// [`resize_grip`] with no pointer paint, for a caller that draws a narrower line of its own.
pub fn line_grip<T: Clone + 'static>(
    axis: Axis,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    focus: &FocusHandle,
    drag: T,
    on_key: impl Fn(GripKey, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (edge, (back, on)) = match axis {
        Axis::Horizontal => (
            div().top_0().w(Space::S3.px()).cursor_col_resize(),
            ("left", "right"),
        ),
        Axis::Vertical => (
            div().left_0().h(Space::S3.px()).cursor_row_resize(),
            ("up", "down"),
        ),
    };
    edge.id(id)
        .role(Role::Splitter)
        .aria_label(label.into())
        .absolute()
        .right_0()
        .bottom_0()
        .track_focus(focus)
        .focus_visible(|style| style.bg(colours::FOCUS.hsla()))
        .on_drag(drag, |_, _, _, cx| cx.new(|_| Empty))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let key = &event.keystroke;
            let pressed = match key.key.as_str() {
                name if name == on => GripKey::On,
                name if name == back => GripKey::Back,
                "home" => GripKey::Home,
                "end" => GripKey::End,
                _ => return,
            };
            if key.modifiers.modified() {
                return;
            }
            cx.stop_propagation();
            on_key(pressed, window, cx);
        })
}

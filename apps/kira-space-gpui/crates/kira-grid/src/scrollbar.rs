//! Overlay scroll thumbs. The vertical one works in rows, so a long result stays exact where a
//! pixel offset would not.

use gpui::{
    AnyElement, Context, DispatchPhase, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled as _, WeakEntity, Window,
    div, px,
};
use kira_ui::mark;
use kira_ui::tokens::colours;

use crate::layout::ScrollTop;
use crate::view::{GUTTER, GridView, row_height};

const WIDTH: f64 = 8.0;
const MIN_THUMB: f64 = 24.0;

/// A held thumb follows the pointer and the release anywhere in the window.
pub(crate) fn follow(grid: WeakEntity<GridView>, window: &mut Window) {
    let moving = grid.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            moving.update(cx, |grid, cx| grid.moved(event, cx)).ok();
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
            grid.update(cx, |grid, cx| grid.released(cx)).ok();
        }
    });
}

/// A thumb held: the pointer position and the scroll position when it was taken.
#[derive(Clone, Copy)]
pub(crate) struct Grab {
    vertical: bool,
    from: f64,
    at: f64,
}

/// Thumb length and offset on a track of `track` pixels, `None` when everything shows.
fn thumb(track: f64, content: f64, position: f64) -> Option<(f64, f64)> {
    if content <= track || track <= 0.0 {
        return None;
    }
    let length = (track * track / content).max(MIN_THUMB).min(track);
    let offset = position / (content - track) * (track - length);
    Some((length, offset.clamp(0.0, track - length)))
}

impl GridView {
    fn content_height(&self) -> f64 {
        self.source.row_count() as f64 * row_height()
    }

    fn vertical_position(&self) -> f64 {
        self.top.row as f64 * row_height() + self.top.offset
    }

    pub(crate) fn scrollbars(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (width, height) = self.size;
        let mut bars = Vec::new();
        if let Some((length, offset)) =
            thumb(height, self.content_height(), self.vertical_position())
        {
            let bar = self.thumb_element(true, cx);
            let bar = bar
                .right_0()
                .top(px(offset as f32))
                .w(px(WIDTH as f32))
                .h(px(length as f32));
            bars.push(mark("grid-scrollbar-y", bar).into_any_element());
        }
        let track = width - GUTTER;
        if let Some((length, offset)) = thumb(track, self.total_width(), self.left) {
            let bar = self.thumb_element(false, cx);
            let bar = bar
                .bottom_0()
                .left(px((GUTTER + offset) as f32))
                .h(px(WIDTH as f32))
                .w(px(length as f32));
            bars.push(mark("grid-scrollbar-x", bar).into_any_element());
        }
        bars
    }

    fn thumb_element(&self, vertical: bool, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id(if vertical { "thumb-y" } else { "thumb-x" })
            .absolute()
            .bg(colours::SCROLLBAR.hsla())
            .hover(|thumb| thumb.bg(colours::SCROLLBAR_HOVER.hsla()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |grid, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let point = event.position;
                    grid.thumb = Some(Grab {
                        vertical,
                        from: f64::from(f32::from(if vertical { point.y } else { point.x })),
                        at: if vertical {
                            grid.vertical_position()
                        } else {
                            grid.left
                        },
                    });
                    cx.notify();
                }),
            )
    }

    pub(crate) fn drag_thumb(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(grab) = self.thumb else {
            return;
        };
        let (width, height) = self.size;
        let (track, content, along) = if grab.vertical {
            (height, self.content_height(), pointer.y)
        } else {
            (width - GUTTER, self.total_width(), pointer.x)
        };
        let Some((length, _)) = thumb(track, content, grab.at) else {
            return;
        };
        let moved = f64::from(f32::from(along)) - grab.from;
        let scale = (content - track) / (track - length).max(1.0);
        let next = (grab.at + moved * scale).clamp(0.0, content - track);
        if grab.vertical {
            self.revealed = None;
            self.top =
                ScrollTop::default().scrolled(next, self.source.row_count(), row_height(), height);
        } else {
            self.left = next;
        }
        cx.notify();
    }
}

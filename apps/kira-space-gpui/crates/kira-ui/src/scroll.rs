//! Overlay scroll thumbs, shown while the pointer is inside their scroller or one is held, as
//! `base.css` shows the web's. `gpui_component`'s `Scrollbar` reveals only under the bar itself.
//!
//! A `div` that scrolls ends with `.thumbs()`, or `.thumbs_of(&handle)` when it tracks a handle
//! already; a virtual list takes `.thumbs_of` with the handle it draws from. Thumbs overlay the
//! content; `.gutter()` keeps the web scrollbar's room free while a column overflows.

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;

use gpui::{
    AbsoluteLength, AnyElement, App, AvailableSpace, Bounds, DefiniteLength, Div, Element,
    ElementId, GlobalElementId, Hitbox, HitboxBehavior, InteractiveElement as _, IntoElement as _,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled, Window, div, point, px, size,
};
use gpui_component::scroll::ScrollbarHandle;

use crate::mark;
use crate::tokens::colours;
use crate::wrap::{Around, Wrapped};

/// The width of a thumb.
pub const WIDTH: f64 = 8.0;
/// The room the web's scrollbar takes from a scroller that overflows.
pub const GUTTER: f32 = 12.0;
const MIN_THUMB: f64 = 24.0;

/// Thumb length and offset on a track of `track` pixels, `None` when everything shows.
pub fn thumb(track: f64, content: f64, position: f64) -> Option<(f64, f64)> {
    // A rounding remainder of layout is no overflow.
    if content <= track + 0.5 || track <= 0.0 {
        return None;
    }
    let length = (track * track / content).max(MIN_THUMB).min(track);
    let offset = position / (content - track) * (track - length);
    Some((length, offset.clamp(0.0, track - length)))
}

/// The box of a thumb, still to be placed and sized.
pub fn thumb_bar(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .bg(colours::SCROLLBAR.hsla())
        .hover(|thumb| thumb.bg(colours::SCROLLBAR_HOVER.hsla()))
}

/// A thumb held: its axis, the pointer and the scroll offset when it was taken.
#[derive(Clone, Copy)]
struct Grab {
    vertical: bool,
    from: Pixels,
    at: Point<Pixels>,
}

#[derive(Clone, Default)]
/// What outlives a frame: element state.
pub struct Kept {
    /// The handle of a scroller that had none.
    handle: ScrollHandle,
    grab: Rc<Cell<Option<Grab>>>,
    /// This frame's layout has the gutter.
    padded: bool,
    /// The offset the view was built with.
    asked: Point<Pixels>,
}

type Handle = Rc<dyn ScrollbarHandle>;

/// A scrolling element with its thumbs. It takes the element's layout and accessibility.
pub type Thumbs<E> = Wrapped<E, Bars<E>>;

/// The thumbs [`Thumbs`] adds around its scroller.
pub struct Bars<E> {
    handle: Option<Handle>,
    /// Gives a scroller with no handle of its own one, so its position can be read.
    track: Option<fn(&mut E, &ScrollHandle)>,
    /// Names the thumbs' state for a scroller with no id of its own.
    at: &'static Location<'static>,
    /// Widens the scroller's right padding by [`GUTTER`].
    pad: Option<fn(&mut E, &Window)>,
}

impl<E: Element + Styled> Thumbs<E> {
    /// Keeps [`GUTTER`] free right of the padding while the content overflows downward, as a web
    /// scroller's scrollbar does.
    #[must_use]
    pub fn gutter(mut self) -> Self {
        self.around.pad = Some(|element, window| {
            let right = &mut element.style().padding.right;
            let own = match *right {
                Some(DefiniteLength::Absolute(length)) => length.to_pixels(window.rem_size()),
                _ => px(0.0),
            };
            let padded = AbsoluteLength::Pixels(own + px(GUTTER));
            *right = Some(DefiniteLength::Absolute(padded));
        });
        self
    }
}

/// Whether the scroller's last layout ran past its height.
fn overflows(handle: &dyn ScrollbarHandle) -> bool {
    let track = f64::from(handle.viewport_bounds().size.height.as_f32());
    let content = f64::from(handle.content_size().height.as_f32());
    thumb(track, content, 0.0).is_some()
}

/// A scroller that tracks a handle already.
pub trait ThumbsOf: Element + Sized {
    #[must_use]
    #[track_caller]
    fn thumbs_of<H: ScrollbarHandle + Clone>(self, handle: &H) -> Thumbs<Self> {
        Wrapped {
            inner: self,
            around: Bars {
                handle: Some(Rc::new(handle.clone())),
                track: None,
                at: Location::caller(),
                pad: None,
            },
        }
    }
}

impl<E: Element> ThumbsOf for E {}

/// A `div` that scrolls and tracks no handle.
pub trait ScrollThumbs: Sized {
    #[must_use]
    #[track_caller]
    fn thumbs(self) -> Thumbs<Self>;
}

impl ScrollThumbs for Stateful<Div> {
    fn thumbs(self) -> Thumbs<Self> {
        Wrapped {
            inner: self,
            around: Bars {
                handle: None,
                track: Some(|element, handle| {
                    let taken = std::mem::replace(element, div().id("thumbs"));
                    *element = taken.track_scroll(handle);
                }),
                at: Location::caller(),
                pad: None,
            },
        }
    }
}

pub struct Prepaint {
    hitbox: Hitbox,
    bars: Vec<AnyElement>,
    handle: Handle,
    grab: Rc<Cell<Option<Grab>>>,
}

impl<E: Element> Around<E> for Bars<E> {
    type Kept = Kept;
    type Extra = Prepaint;

    fn id(&self, inner: &E) -> Option<ElementId> {
        inner.id().or(Some(ElementId::CodeLocation(*self.at)))
    }

    fn inner_id<'a>(
        &self,
        inner: &E,
        id: Option<&'a GlobalElementId>,
    ) -> Option<&'a GlobalElementId> {
        inner.id().and(id)
    }

    fn before_layout(
        &mut self,
        inner: &mut E,
        id: Option<&GlobalElementId>,
        window: &mut Window,
    ) -> Kept {
        let mut kept = window.with_optional_element_state(id, |kept: Option<Option<Kept>>, _| {
            let kept = kept.flatten().unwrap_or_default();
            (kept.clone(), Some(kept))
        });
        if let Some(track) = self.track.take() {
            track(inner, &kept.handle);
        }
        kept.asked = match &self.handle {
            Some(handle) => handle.offset(),
            None => kept.handle.offset(),
        };
        if let Some(pad) = self.pad {
            kept.padded = match &self.handle {
                Some(handle) => overflows(handle.as_ref()),
                None => overflows(&kept.handle),
            };
            if kept.padded {
                pad(inner, window);
            }
        }
        kept
    }

    fn prepaint(
        &mut self,
        inner: &E,
        bounds: Bounds<Pixels>,
        kept: &Kept,
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        // After the scroller's hitboxes, so a child that occludes does not count as covering it.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let handle = self
            .handle
            .clone()
            .unwrap_or_else(|| Rc::new(kept.handle.clone()));
        // Layout alone knows the overflow and clamps an offset past an end, so a view built with
        // either takes one more frame.
        let repad = self.pad.is_some() && overflows(handle.as_ref()) != kept.padded;
        if repad || handle.offset() != kept.asked {
            let view = window.current_view();
            cx.defer(move |cx| cx.notify(view));
        }
        let owner = inner.id().map(|id| id.to_string()).unwrap_or_default();
        let grab = kept.grab.clone();
        let bars = bars(&handle, &grab, &owner, bounds, window, cx);
        Prepaint {
            hitbox,
            bars,
            handle,
            grab,
        }
    }

    fn after_paint(
        &mut self,
        bounds: Bounds<Pixels>,
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        if prepaint.bars.is_empty() {
            return;
        }
        // Hover stays under keyboard input, as CSS `:hover` does.
        let inside = prepaint.hitbox.is_hovered(window)
            || (window.last_input_was_keyboard() && bounds.contains(&window.mouse_position()));
        let shown = inside || prepaint.grab.get().is_some();
        if shown {
            for bar in &mut prepaint.bars {
                bar.paint(window, cx);
            }
        }
        follow(prepaint, shown, window);
    }
}

/// Redraws when the pointer crosses the scroller's edge, and moves a held thumb.
fn follow(prepaint: &Prepaint, shown: bool, window: &mut Window) {
    let view = window.current_view();
    let (hitbox, handle, grab) = (
        prepaint.hitbox.clone(),
        prepaint.handle.clone(),
        prepaint.grab.clone(),
    );
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if !phase.bubble() {
            return;
        }
        if let Some(held) = grab.get() {
            drag(&handle, held, event.position);
            cx.notify(view);
        } else if hitbox.is_hovered(window) != shown {
            cx.notify(view);
        }
    });
    if shown {
        window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| cx.notify(view));
    }
    let grab = prepaint.grab.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase.bubble() && event.button == MouseButton::Left && grab.take().is_some() {
            cx.notify(view);
        }
    });
}

fn drag(handle: &Handle, held: Grab, pointer: Point<Pixels>) {
    let view = handle.viewport_bounds().size;
    let content = handle.content_size();
    let (track, content, at, along) = if held.vertical {
        (view.height, content.height, held.at.y, pointer.y)
    } else {
        (view.width, content.width, held.at.x, pointer.x)
    };
    let (track, content) = (f64::from(track.as_f32()), f64::from(content.as_f32()));
    let start = -f64::from(at.as_f32());
    let Some((length, _)) = thumb(track, content, start) else {
        return;
    };
    let moved = f64::from((along - held.from).as_f32());
    let scale = (content - track) / (track - length).max(1.0);
    let next = -px((start + moved * scale).clamp(0.0, content - track) as f32);
    let mut offset = handle.offset();
    if held.vertical {
        offset.y = next;
    } else {
        offset.x = next;
    }
    handle.set_offset(offset);
}

/// The thumbs of each axis that overflows, laid out on the scroller's edges.
fn bars(
    handle: &Handle,
    grab: &Rc<Cell<Option<Grab>>>,
    owner: &str,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let content = handle.content_size();
    let offset = handle.offset();
    let width = px(WIDTH as f32);
    let mut out = Vec::new();
    for vertical in [true, false] {
        let (track, content, position) = if vertical {
            (bounds.size.height, content.height, -offset.y)
        } else {
            (bounds.size.width, content.width, -offset.x)
        };
        let Some((length, at)) = thumb(
            f64::from(track.as_f32()),
            f64::from(content.as_f32()),
            f64::from(position.as_f32()),
        ) else {
            continue;
        };
        let (length, at) = (px(length as f32), px(at as f32));
        let (origin, extent, id, testid) = if vertical {
            (
                point(bounds.right() - width, bounds.top() + at),
                size(width, length),
                "thumb-y",
                "scroll-thumb-y",
            )
        } else {
            (
                point(bounds.left() + at, bounds.bottom() - width),
                size(length, width),
                "thumb-x",
                "scroll-thumb-x",
            )
        };
        let (handle, grab) = (handle.clone(), grab.clone());
        let bar = thumb_bar(id)
            .w(extent.width)
            .h(extent.height)
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let pointer = event.position;
                    grab.set(Some(Grab {
                        vertical,
                        from: if vertical { pointer.y } else { pointer.x },
                        at: handle.offset(),
                    }));
                    window.refresh();
                },
            );
        let mut bar = mark(testid, bar)
            .data("of", owner.to_owned())
            .into_any_element();
        let space = size(
            AvailableSpace::Definite(extent.width),
            AvailableSpace::Definite(extent.height),
        );
        bar.layout_as_root(space, window, cx);
        bar.prepaint_at(origin, window, cx);
        out.push(bar);
    }
    out
}

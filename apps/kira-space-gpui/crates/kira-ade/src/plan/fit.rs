//! A line of items that fit whole, the rest counted in "+N", after an optional step that gives
//! way first: a card's and the task header's status cell, and a branch row's landed marks.
//!
//! A flex row can only shrink or clip a child, so the items are measured and picked here.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Size, Style, Window, point, px, size,
};

/// The step's words, at their own width or cut to the one given.
pub(super) type Step = Box<dyn Fn(Option<Pixels>, &App) -> AnyElement>;

#[derive(Clone, Copy)]
pub(super) enum FitWidth {
    Fixed(Pixels),
    /// The free room of its flex line.
    Fill,
    /// As wide as all it holds, and no wider than `max`.
    Hug {
        max: Pixels,
    },
}

/// One item and how long it stays: the lowest rank leaves first, the draw order stays.
pub(super) struct Item {
    pub(super) rank: usize,
    pub(super) element: AnyElement,
}

pub(super) struct FitRow {
    pub(super) width: FitWidth,
    pub(super) height: Pixels,
    pub(super) gap: Pixels,
    pub(super) step: Option<Step>,
    pub(super) items: Vec<Item>,
    /// Items left out before fitting.
    pub(super) left_out: usize,
    pub(super) more: Box<dyn Fn(usize) -> AnyElement>,
    pub(super) tail: Option<AnyElement>,
    /// Lays the line against the right edge.
    pub(super) align_end: bool,
}

/// The parts at their own widths.
pub(super) struct Measured {
    step: Option<Pixels>,
    items: Vec<(usize, AnyElement, Size<Pixels>)>,
    tail: Option<(AnyElement, Size<Pixels>)>,
}

fn measure(element: &mut AnyElement, window: &mut Window, cx: &mut App) -> Size<Pixels> {
    let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    element.layout_as_root(space, window, cx)
}

impl FitRow {
    fn measure_parts(&mut self, window: &mut Window, cx: &mut App) -> Measured {
        let step = self
            .step
            .as_ref()
            .map(|step| measure(&mut step(None, cx), window, cx).width);
        let items = std::mem::take(&mut self.items)
            .into_iter()
            .map(|mut item| {
                let drawn = measure(&mut item.element, window, cx);
                (item.rank, item.element, drawn)
            })
            .collect();
        let tail = self.tail.take().map(|mut tail| {
            let drawn = measure(&mut tail, window, cx);
            (tail, drawn)
        });
        Measured { step, items, tail }
    }

    /// The width that draws every part whole.
    fn natural(&self, parts: &Measured, window: &mut Window, cx: &mut App) -> Pixels {
        let more =
            (self.left_out > 0).then(|| measure(&mut (self.more)(self.left_out), window, cx).width);
        parts
            .step
            .into_iter()
            .chain(parts.items.iter().map(|item| item.2.width))
            .chain(more)
            .chain(parts.tail.iter().map(|tail| tail.1.width))
            .reduce(|used, width| used + self.gap + width)
            .unwrap_or_default()
    }
}

impl Element for FitRow {
    type RequestLayoutState = Option<Measured>;
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Option<Measured>) {
        let mut style = Style::default();
        style.size.height = self.height.into();
        let parts = match self.width {
            FitWidth::Fixed(width) => {
                style.size.width = width.into();
                style.flex_shrink = 0.;
                None
            }
            FitWidth::Fill => {
                style.flex_grow = 1.;
                style.min_size.width = px(0.).into();
                None
            }
            FitWidth::Hug { max } => {
                let parts = self.measure_parts(window, cx);
                // A fraction of a pixel short would drop the last item.
                let natural = self.natural(&parts, window, cx).ceil();
                style.size.width = natural.min(max).into();
                style.flex_shrink = 0.;
                Some(parts)
            }
        };
        (window.request_layout(style, [], cx), parts)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        parts: &mut Option<Measured>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let gap = self.gap;
        let Measured {
            step: step_width,
            mut items,
            mut tail,
        } = parts
            .take()
            .unwrap_or_else(|| self.measure_parts(window, cx));
        let after_step = if step_width.is_some() { gap } else { px(0.) };
        let mut hidden = self.left_out;
        let (mut more, used) = loop {
            let more = (hidden > 0).then(|| {
                let mut more = (self.more)(hidden);
                let drawn = measure(&mut more, window, cx);
                (more, drawn)
            });
            let widths = items
                .iter()
                .map(|item| item.2.width)
                .chain(more.iter().map(|more| more.1.width))
                .chain(tail.iter().map(|tail| tail.1.width));
            let used = widths
                .reduce(|used, width| used + gap + width)
                .map_or(px(0.), |used| used + after_step);
            // The step gives way to the most urgent item only.
            let step = step_width.filter(|_| items.len() > 1).unwrap_or_default();
            if items.is_empty() || used + step <= bounds.size.width {
                break (more, used);
            }
            let lowest = items
                .iter()
                .enumerate()
                .min_by_key(|(_, item)| item.0)
                .map_or(0, |(at, _)| at);
            items.remove(lowest);
            hidden += 1;
        };

        let step = self.step.as_ref().zip(step_width).map(|(step, natural)| {
            let room = (bounds.size.width - used).min(natural).max(px(0.));
            let mut step = step(Some(room), cx);
            let drawn = measure(&mut step, window, cx);
            (step, size(room, drawn.height))
        });
        let drawn = step
            .into_iter()
            .chain(items.into_iter().map(|item| (item.1, item.2)))
            .chain(more.take())
            .chain(tail.take())
            .collect::<Vec<_>>();
        let mut x = bounds.origin.x;
        if self.align_end {
            let whole = drawn
                .iter()
                .map(|(_, drawn)| drawn.width)
                .reduce(|used, width| used + gap + width)
                .unwrap_or_default();
            x += (bounds.size.width - whole).max(px(0.));
        }
        let mut placed = Vec::new();
        for (mut element, drawn) in drawn {
            let y = bounds.origin.y + (bounds.size.height - drawn.height) / 2.;
            element.prepaint_at(point(x, y), window, cx);
            x += drawn.width + gap;
            placed.push(element);
        }
        placed
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Option<Measured>,
        placed: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for element in placed {
            element.paint(window, cx);
        }
    }
}

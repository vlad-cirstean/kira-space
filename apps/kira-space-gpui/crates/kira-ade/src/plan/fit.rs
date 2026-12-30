//! A line of items that fit whole, the rest counted in "+N": a branch row's landed marks.
//!
//! A flex row can only shrink or clip a child, so the items are measured and picked here.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Size, Style, Window, point, px, size,
};

/// One item and how long it stays: the lowest rank leaves first, the draw order stays.
pub(super) struct Item {
    pub(super) rank: usize,
    pub(super) element: AnyElement,
}

pub(super) struct FitRow {
    pub(super) height: Pixels,
    pub(super) gap: Pixels,
    pub(super) items: Vec<Item>,
    pub(super) more: Box<dyn Fn(usize) -> AnyElement>,
    /// Lays the line against the right edge.
    pub(super) align_end: bool,
}

fn measure(element: &mut AnyElement, window: &mut Window, cx: &mut App) -> Size<Pixels> {
    let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    element.layout_as_root(space, window, cx)
}

impl Element for FitRow {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        // The free room of its flex line.
        let mut style = Style::default();
        style.size.height = self.height.into();
        style.flex_grow = 1.;
        style.min_size.width = px(0.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let gap = self.gap;
        let mut items: Vec<(usize, AnyElement, Size<Pixels>)> = std::mem::take(&mut self.items)
            .into_iter()
            .map(|mut item| {
                let drawn = measure(&mut item.element, window, cx);
                (item.rank, item.element, drawn)
            })
            .collect();
        let mut hidden = 0;
        let mut more = loop {
            let more = (hidden > 0).then(|| {
                let mut more = (self.more)(hidden);
                let drawn = measure(&mut more, window, cx);
                (more, drawn)
            });
            let used = items
                .iter()
                .map(|item| item.2.width)
                .chain(more.iter().map(|more| more.1.width))
                .reduce(|used, width| used + gap + width)
                .unwrap_or_default();
            if items.is_empty() || used <= bounds.size.width {
                break more;
            }
            let lowest = items
                .iter()
                .enumerate()
                .min_by_key(|(_, item)| item.0)
                .map_or(0, |(at, _)| at);
            items.remove(lowest);
            hidden += 1;
        };

        let drawn = items
            .into_iter()
            .map(|item| (item.1, item.2))
            .chain(more.take())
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
        (): &mut (),
        placed: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for element in placed {
            element.paint(window, cx);
        }
    }
}

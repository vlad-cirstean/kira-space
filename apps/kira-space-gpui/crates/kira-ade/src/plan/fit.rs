//! A card's status line: the step and the badges that fit whole, the rest counted in "+N".
//!
//! A flex row can only shrink or clip a child, so the badges are measured and picked here.

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Size, Style, Window, point, px, size,
};

/// The step's words, at their own width or cut to the one given.
pub(super) type Step = Box<dyn Fn(Option<Pixels>, &App) -> AnyElement>;

pub(super) struct FitRow {
    pub(super) width: Pixels,
    pub(super) height: Pixels,
    pub(super) gap: Pixels,
    pub(super) step: Option<Step>,
    /// Most urgent first.
    pub(super) badges: Vec<AnyElement>,
    /// Waits left out before fitting.
    pub(super) left_out: usize,
    pub(super) more: Box<dyn Fn(usize) -> AnyElement>,
    pub(super) tail: Option<AnyElement>,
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
        let mut style = Style::default();
        style.size.width = self.width.into();
        style.size.height = self.height.into();
        style.flex_shrink = 0.;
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
        let step_width = self
            .step
            .as_ref()
            .map(|step| measure(&mut step(None, cx), window, cx).width);
        let mut badges: Vec<(AnyElement, Size<Pixels>)> = std::mem::take(&mut self.badges)
            .into_iter()
            .map(|mut badge| {
                let drawn = measure(&mut badge, window, cx);
                (badge, drawn)
            })
            .collect();
        let mut tail = self.tail.take().map(|mut tail| {
            let drawn = measure(&mut tail, window, cx);
            (tail, drawn)
        });
        let after_step = if step_width.is_some() { gap } else { px(0.) };
        let mut shown = badges.len();
        let (mut more, used) = loop {
            let hidden = badges.len() - shown + self.left_out;
            let more = (hidden > 0).then(|| {
                let mut more = (self.more)(hidden);
                let drawn = measure(&mut more, window, cx);
                (more, drawn)
            });
            let widths = badges[..shown]
                .iter()
                .chain(&more)
                .chain(&tail)
                .map(|(_, drawn)| drawn.width);
            let used = widths
                .reduce(|used, width| used + gap + width)
                .map_or(px(0.), |used| used + after_step);
            // The step gives way to the most urgent badge only.
            let step = step_width.filter(|_| shown > 1).unwrap_or_default();
            if shown == 0 || used + step <= bounds.size.width {
                break (more, used);
            }
            shown -= 1;
        };
        badges.truncate(shown);

        let step = self.step.as_ref().zip(step_width).map(|(step, natural)| {
            let room = (bounds.size.width - used).min(natural).max(px(0.));
            let mut step = step(Some(room), cx);
            let drawn = measure(&mut step, window, cx);
            (step, size(room, drawn.height))
        });
        let mut x = bounds.origin.x;
        let mut placed = Vec::new();
        for (mut element, drawn) in step
            .into_iter()
            .chain(badges)
            .chain(more.take())
            .chain(tail.take())
        {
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

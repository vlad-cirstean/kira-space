use std::ops::Range;
use std::panic::Location;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, HighlightStyle, Hsla, InspectorElementId,
    IntoElement, LayoutId, Pixels, SharedString, StyledText, Window,
};

use super::Text;
use super::record::{self, TextNode};

impl IntoElement for Text {
    type Element = MarkedText;

    fn into_element(self) -> Self::Element {
        MarkedText {
            inner: self.styled(),
            content: self.content,
            highlights: self.highlights,
        }
    }
}

pub struct MarkedText {
    inner: StyledText,
    content: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

/// The colour of each byte range of a `len` byte string, as `StyledText` shapes it.
fn runs(
    len: usize,
    base: Hsla,
    highlights: &[(Range<usize>, HighlightStyle)],
) -> Vec<(Range<usize>, Hsla)> {
    let mut out: Vec<(Range<usize>, Hsla)> = Vec::new();
    let mut push = |range: Range<usize>, color: Hsla| {
        if range.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((last, was)) if *was == color && last.end == range.start => last.end = range.end,
            _ => out.push((range, color)),
        }
    };
    let mut at = 0;
    for (range, style) in highlights {
        let range = range.start.min(len)..range.end.min(len);
        push(at..range.start, base);
        push(
            range.clone(),
            style.color.map_or(base, |color| base.blend(color)),
        );
        at = range.end;
    }
    push(at..len, base);
    out
}

impl Element for MarkedText {
    /// The text colour in force when the text was shaped.
    type RequestLayoutState = Hsla;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let color = window.text_style().color;
        let (layout, ()) = self.inner.request_layout(id, inspector_id, window, cx);
        (layout, color)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .prepaint(id, inspector_id, bounds, &mut (), window, cx);
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        color: &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .paint(id, inspector_id, bounds, &mut (), &mut (), window, cx);
        let shown = self.inner.layout().text();
        // A truncated text is measured in full too.
        record::note(&self.content);
        record::note(&shown);
        let clip = window.content_mask().bounds.intersect(&bounds);
        let opacity = record::opacity();
        let mut runs = runs(self.content.len(), *color, &self.highlights);
        for (_, colour) in &mut runs {
            colour.a *= opacity;
        }
        // The whole string, as a browser holds it under `text-overflow: ellipsis`.
        record::text(TextNode {
            runs,
            text: self.content.to_string(),
            bounds,
            clip: (!clip.is_empty()).then_some(clip),
        });
    }
}

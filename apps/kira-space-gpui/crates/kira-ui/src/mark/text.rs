use std::ops::Range;
use std::panic::Location;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, StyledText, TextAlign,
    TextLayout, Window, size,
};
use gpui_base::{SelectableText, TextSelectionHandle};

use super::Text;
use super::record::{self, Font, TextNode};

impl IntoElement for Text {
    type Element = MarkedText;

    fn into_element(self) -> Self::Element {
        let drawn = self.drawn();
        let inner = match self.selectable {
            Some(id) => Inner::Selectable(Box::new(SelectableText::new(id, self.content.clone()))),
            None => Inner::Plain(self.styled()),
        };
        MarkedText {
            inner,
            caps: self.caps,
            content: self.content,
            drawn,
            highlights: self.highlights,
            marked_ranges: self.marked_ranges,
        }
    }
}

/// Who paints the glyphs.
enum Inner {
    Plain(StyledText),
    /// Its layout is its own: a spec reads the string and its box, no ink or runs of ranges.
    Selectable(Box<SelectableText>),
}

pub struct MarkedText {
    inner: Inner,
    content: SharedString,
    caps: bool,
    /// The string the glyphs are shaped from: `content` in capitals or with break points.
    drawn: SharedString,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    marked_ranges: Vec<(&'static str, Vec<Range<usize>>)>,
}

/// The box of each highlighted range, on the line where it starts.
fn range_bounds<'a>(
    layout: &'a TextLayout,
    ranges: &'a [Range<usize>],
) -> impl Iterator<Item = (Range<usize>, Bounds<Pixels>)> + 'a {
    let height = layout.line_height();
    ranges.iter().filter_map(move |range| {
        let from = layout.position_for_index(range.start)?;
        let to = layout.position_for_index(range.end)?;
        let right = if to.y == from.y {
            to.x
        } else {
            layout.bounds().right()
        };
        let bounds = Bounds::new(from, size(right - from.x, height));
        Some((range.clone(), bounds))
    })
}

/// The colour of each byte range of a `len` byte string, as `StyledText` shapes it.
fn runs(
    len: usize,
    base: Hsla,
    highlights: &[(Range<usize>, HighlightStyle)],
) -> Vec<(Range<usize>, Hsla, Option<f32>)> {
    let mut out: Vec<(Range<usize>, Hsla, Option<f32>)> = Vec::new();
    let mut push = |range: Range<usize>, color: Hsla, weight: Option<f32>| {
        if range.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((last, was, heavy))
                if *was == color && *heavy == weight && last.end == range.start =>
            {
                last.end = range.end;
            }
            _ => out.push((range, color, weight)),
        }
    };
    let mut at = 0;
    for (range, style) in highlights {
        let range = range.start.min(len)..range.end.min(len);
        push(at..range.start, base, None);
        push(
            range.clone(),
            style.color.map_or(base, |color| base.blend(color)),
            style.font_weight.map(|weight| weight.0),
        );
        at = range.end;
    }
    push(at..len, base, None);
    out
}

/// The style in force when the text was shaped.
pub struct Shaped {
    pub(super) color: Hsla,
    pub(super) font: Font,
    pub(super) align: TextAlign,
}

impl Shaped {
    pub(super) fn now(window: &Window) -> Self {
        let style = window.text_style();
        Self {
            color: style.color,
            font: Font {
                size: style.font_size.to_pixels(window.rem_size()),
                weight: style.font_weight.0,
                family: style.font_family,
            },
            align: style.text_align,
        }
    }
}

/// Where the glyphs of a one-line text are.
fn ink(layout: &TextLayout, bounds: Bounds<Pixels>, align: TextAlign) -> Option<(Pixels, Pixels)> {
    let from = layout.position_for_index(0)?;
    let to = layout.position_for_index(layout.text().len())?;
    if to.y != from.y {
        return None;
    }
    let width = to.x - from.x;
    // Alignment is applied as the line is painted, after the positions read here.
    let shift = match align {
        TextAlign::Left => Pixels::ZERO,
        TextAlign::Center => (bounds.size.width - width) / 2.,
        TextAlign::Right => bounds.size.width - width,
    };
    Some((from.x + shift, width))
}

impl Element for MarkedText {
    type RequestLayoutState = (Shaped, Option<TextSelectionHandle>);
    type PrepaintState = (
        Vec<(&'static str, Range<usize>, Bounds<Pixels>, Hitbox)>,
        Option<Hitbox>,
    );

    fn id(&self) -> Option<ElementId> {
        match &self.inner {
            Inner::Plain(_) => None,
            Inner::Selectable(inner) => inner.id(),
        }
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
        let shaped = Shaped::now(window);
        // Noted before painting: a list shapes rows past its view that it never paints.
        record::note(&self.content);
        if self.drawn != self.content {
            record::note(&self.drawn);
        }
        match &mut self.inner {
            Inner::Plain(inner) => {
                let (layout, ()) = inner.request_layout(id, inspector_id, window, cx);
                (layout, (shaped, None))
            }
            Inner::Selectable(inner) => {
                let (layout, handle) = inner.request_layout(id, inspector_id, window, cx);
                (layout, (shaped, Some(handle)))
            }
        }
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let inner = match (&mut self.inner, &mut state.1) {
            (Inner::Selectable(inner), Some(handle)) => {
                let hitbox = inner.prepaint(id, inspector_id, bounds, handle, window, cx);
                return (Vec::new(), Some(hitbox));
            }
            (Inner::Plain(inner), _) => inner,
            (Inner::Selectable(_), None) => unreachable!("laid out with its handle"),
        };
        inner.prepaint(id, inspector_id, bounds, &mut (), window, cx);
        record::note(&inner.layout().text());
        let mut out = Vec::new();
        for (testid, set) in &self.marked_ranges {
            for (range, at) in range_bounds(inner.layout(), set) {
                let hitbox = window.insert_hitbox(at, HitboxBehavior::Normal);
                out.push((*testid, range, at, hitbox));
            }
        }
        (out, None)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (style, handle) = state;
        let (ranges, hitbox) = prepaint;
        match (&mut self.inner, handle, hitbox) {
            (Inner::Plain(inner), ..) => {
                inner.paint(id, inspector_id, bounds, &mut (), &mut (), window, cx);
            }
            (Inner::Selectable(inner), Some(handle), Some(hitbox)) => {
                inner.paint(id, inspector_id, bounds, handle, hitbox, window, cx);
            }
            (Inner::Selectable(_), ..) => unreachable!("laid out and placed"),
        }
        let layout = match &self.inner {
            Inner::Plain(inner) => Some(inner.layout()),
            Inner::Selectable(_) => None,
        };
        let shown = layout.map_or_else(|| self.content.to_string(), TextLayout::text);
        // The whole string, as a browser holds it under `text-overflow: ellipsis`.
        let drawn = &self.drawn;
        let clip = window.content_mask().bounds.intersect(&bounds);
        let opacity = record::opacity();
        let mut runs = runs(self.content.len(), style.color, &self.highlights);
        for (_, colour, _) in &mut runs {
            colour.a *= opacity;
        }
        for (testid, range, at, hitbox) in ranges.drain(..) {
            // The range's own colours, so a reader of its style sees them.
            let own = runs
                .iter()
                .filter(|(run, ..)| run.start < range.end && run.end > range.start)
                .map(|(run, colour, weight)| {
                    let from = run.start.max(range.start) - range.start;
                    let to = run.end.min(range.end) - range.start;
                    (from..to, *colour, *weight)
                })
                .collect();
            record::begin(record::Node::plain(testid, at, clip, hitbox));
            record::text(TextNode {
                text: self.content[range].to_owned(),
                bounds: at,
                clip: (!clip.is_empty()).then_some(clip),
                truncated: false,
                runs: own,
                echo: true,
                shown: None,
                field: false,
                font: Some(style.font.clone()),
                ink: None,
                align: style.align,
            });
            record::end();
        }
        record::text(TextNode {
            truncated: shown.as_str() != drawn.as_ref(),
            shown: self.caps.then(|| drawn.to_string()),
            runs,
            text: self.content.to_string(),
            echo: false,
            field: false,
            font: Some(style.font.clone()),
            ink: layout.and_then(|layout| ink(layout, bounds, style.align)),
            align: style.align,
            bounds,
            clip: (!clip.is_empty()).then_some(clip),
        });
    }
}

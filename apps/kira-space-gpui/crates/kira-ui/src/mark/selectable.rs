//! [`SelectableText`] that a spec reads as it reads [`super::text`].

use std::panic::Location;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    SharedString, TextAlign, Window,
};
use gpui_base::SelectableText;

use super::record::{self, Font, TextNode};

pub struct MarkedSelectable {
    pub(super) inner: SelectableText,
    pub(super) content: SharedString,
}

impl Element for MarkedSelectable {
    type RequestLayoutState = (
        <SelectableText as Element>::RequestLayoutState,
        (gpui::Hsla, Font, TextAlign),
    );
    type PrepaintState = <SelectableText as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.inner.id()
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
        let style = window.text_style();
        let font = Font {
            size: style.font_size.to_pixels(window.rem_size()),
            weight: style.font_weight.0,
            family: style.font_family,
        };
        record::note(&self.content);
        let (layout, state) = self.inner.request_layout(id, inspector_id, window, cx);
        (layout, (state, (style.color, font, style.text_align)))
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
        self.inner
            .prepaint(id, inspector_id, bounds, &mut state.0, window, cx)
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
        self.inner
            .paint(id, inspector_id, bounds, &mut state.0, prepaint, window, cx);
        let (colour, font, align) = &state.1;
        let mut colour = *colour;
        colour.a *= record::opacity();
        let clip = window.content_mask().bounds.intersect(&bounds);
        record::text(TextNode {
            text: self.content.to_string(),
            bounds,
            clip: (!clip.is_empty()).then_some(clip),
            truncated: false,
            runs: vec![(0..self.content.len(), colour, None)],
            echo: false,
            shown: None,
            field: false,
            font: Some(font.clone()),
            ink: None,
            align: *align,
        });
    }
}

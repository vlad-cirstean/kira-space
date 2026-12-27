//! The brand mark of a connection's engine, the web's `EngineIcon.vue`: layers of one colour each.

use gpui::{App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div, px, rgb};
use gpui_component::Icon;

type Layers = &'static [(&'static str, u32)];
static ENGINES: &[(&str, Layers)] = include!(concat!(env!("OUT_DIR"), "/engines.rs"));

#[derive(IntoElement)]
pub struct EngineIcon {
    layers: Layers,
    size: f32,
}

/// The 16 px mark of a connection kind; `None` for a kind with no mark.
pub fn engine_icon(kind: &str) -> Option<EngineIcon> {
    let (_, layers) = ENGINES.iter().find(|(name, _)| *name == kind)?;
    Some(EngineIcon { layers, size: 16.0 })
}

impl EngineIcon {
    /// The box edge in pixels.
    #[must_use]
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for EngineIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .relative()
            .flex_none()
            .size(px(self.size))
            .children(self.layers.iter().map(move |&(svg, colour)| {
                let glyph = Icon::empty().data(svg.as_bytes()).size(px(self.size));
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .text_color(rgb(colour))
                    .child(glyph)
            }))
    }
}

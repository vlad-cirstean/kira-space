//! A block of literal text (command, payload, config snippet) in the data font.

use std::ops::Range;

use gpui::{
    App, ElementId, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::ActiveTheme as _;

use crate::ScrollThumbs as _;
use crate::mark::{mark, selectable, text};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

/// A read-only block of text in the data font; `error` tints it.
#[derive(IntoElement)]
pub struct CodeBlock {
    testid: SharedString,
    content: SharedString,
    error: bool,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

pub fn code_block(testid: impl Into<SharedString>, content: impl Into<SharedString>) -> CodeBlock {
    CodeBlock {
        testid: testid.into(),
        content: content.into(),
        error: false,
        highlights: Vec::new(),
    }
}

impl CodeBlock {
    /// Syntax colours by byte range of the content, each readable as an `editor-token`.
    #[must_use]
    pub fn highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        self.highlights = highlights.into_iter().collect();
        self
    }

    #[must_use]
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for CodeBlock {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colour = if self.error {
            colours::ERROR
        } else {
            colours::FG
        };
        let scroll_id = ElementId::Name(format!("{}-scroll", self.testid).into());
        // The web's `pre` is selectable; a highlighted block keeps its marks instead.
        let content = if self.highlights.is_empty() {
            let id = ElementId::Name(format!("{}-text", self.testid).into());
            selectable(id, self.content).into_any_element()
        } else {
            text(self.content)
                .highlights(self.highlights)
                .mark_highlights("editor-token")
                .into_any_element()
        };
        mark(
            self.testid,
            div()
                .id(scroll_id)
                .w_full()
                .max_h(px(lengths::ROW_HEIGHT * 12.0))
                .overflow_y_scroll()
                .radius_sm()
                .bg(colours::BG.hsla())
                .px(px(lengths::S_3))
                .py(px(lengths::S_2))
                .font_family(cx.theme().mono_font_family.clone())
                .text_scale(TextSize::Sm)
                .text_color(colour.hsla())
                .child(content)
                .thumbs(),
        )
        // The web's `pre`.
        .font_data()
        .flag("error", self.error)
    }
}

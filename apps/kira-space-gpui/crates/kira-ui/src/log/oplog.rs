//! Parts of the operation log: a step row and a code block, over plain data.

use crate::ScrollThumbs as _;
use std::ops::Range;

use gpui::{
    App, ElementId, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::ActiveTheme as _;

use crate::icon::icon;
use crate::mark::{mark, selectable, text};
use crate::style::{KiraStyle as _, TextSize, Truncate};
use crate::tokens::{colours, lengths};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepState {
    Running,
    Done,
    Failed,
    Cancelled,
}

impl StepState {
    fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Running => "loading",
            Self::Done => "check",
            Self::Failed => "error",
            Self::Cancelled => "circle-slash",
        }
    }

    fn tone(self) -> gpui::Hsla {
        match self {
            Self::Running => colours::INFO,
            Self::Done => colours::OK,
            Self::Failed => colours::ERROR,
            Self::Cancelled => colours::FG_MUTED,
        }
        .hsla()
    }
}

/// One step of an operation: state glyph, title, optional detail and duration text.
#[derive(IntoElement)]
pub struct OpLogStep {
    testid: SharedString,
    title: SharedString,
    state: StepState,
    detail: Option<SharedString>,
    duration: Option<SharedString>,
}

pub fn op_log_step(
    testid: impl Into<SharedString>,
    title: impl Into<SharedString>,
    state: StepState,
) -> OpLogStep {
    OpLogStep {
        testid: testid.into(),
        title: title.into(),
        state,
        detail: None,
        duration: None,
    }
}

impl OpLogStep {
    #[must_use]
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Already formatted text, as `format::duration` gives it.
    #[must_use]
    pub fn duration(mut self, duration: impl Into<SharedString>) -> Self {
        self.duration = Some(duration.into());
        self
    }
}

impl RenderOnce for OpLogStep {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_3))
            .h(px(lengths::ROW_HEIGHT))
            .px(px(lengths::S_3))
            .text_scale(TextSize::Md)
            .child(
                div()
                    .text_color(self.state.tone())
                    .child(icon(self.state.glyph()).spinning(self.state == StepState::Running)),
            )
            .child(
                div()
                    .truncated(Truncate::End)
                    .child(mark(format!("{}-title", self.testid), text(self.title))),
            );
        if let Some(detail) = self.detail {
            row = row.child(
                div()
                    .truncated(Truncate::End)
                    .flex_1()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(mark(format!("{}-detail", self.testid), text(detail))),
            );
        }
        if let Some(duration) = self.duration {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(mark(format!("{}-duration", self.testid), text(duration))),
            );
        }
        mark(self.testid, row).data("status", self.state.name())
    }
}

/// A read-only block of text in the data font; `error` tints it.
#[derive(IntoElement)]
pub struct OpLogCodeBlock {
    testid: SharedString,
    content: SharedString,
    error: bool,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
}

pub fn op_log_code_block(
    testid: impl Into<SharedString>,
    content: impl Into<SharedString>,
) -> OpLogCodeBlock {
    OpLogCodeBlock {
        testid: testid.into(),
        content: content.into(),
        error: false,
        highlights: Vec::new(),
    }
}

impl OpLogCodeBlock {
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

impl RenderOnce for OpLogCodeBlock {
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

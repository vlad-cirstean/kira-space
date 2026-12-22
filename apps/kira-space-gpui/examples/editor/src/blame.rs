//! Stand-in for inline blame: one fixed line gets muted text after its last character.

use std::ops::Range;

use anyhow::Result;
use gpui::{App, SharedString, Task, Window};
use gpui_component::input::{InlayHintProvider, Position, Rope, RopeExt as _};
use lsp_types::{InlayHint, InlayHintLabel};

pub(crate) const TEXT: &str = "Ada Lovelace, 3 days ago  a1b2c3d fix order totals";

pub(crate) struct FixedLine {
    /// Zero-based line.
    pub line: u32,
    pub text: SharedString,
}

impl InlayHintProvider for FixedLine {
    fn inlay_hints(
        &self,
        text: &Rope,
        range: Range<usize>,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<Vec<InlayHint>>> {
        let start = text.position_to_offset(&Position::new(self.line, 0));
        let hints = range
            .contains(&start)
            .then(|| InlayHint {
                // A column past the end clamps to the end of the line.
                position: Position::new(self.line, u32::MAX),
                label: InlayHintLabel::String(self.text.to_string()),
                kind: None,
                text_edits: None,
                tooltip: None,
                padding_left: Some(true),
                padding_right: None,
                data: None,
            })
            .into_iter()
            .collect();
        Task::ready(Ok(hints))
    }
}

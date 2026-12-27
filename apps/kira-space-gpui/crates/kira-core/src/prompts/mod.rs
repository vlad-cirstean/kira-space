//! Prompts that wait on the user: when one may take the screen, unsaved prompt edits, recent picks.

pub mod gate;
pub mod llm_drafts;
pub mod picker_recents;

use kira_wire::{llmprompts, scripts};

/// A part of a previewed prompt: fixed words, or a variable's value.
pub trait PreviewPart {
    fn shown(&self) -> &str;
}

macro_rules! preview_part {
    ($($part:ty),+) => {$(
        impl PreviewPart for $part {
            fn shown(&self) -> &str {
                if self.var.is_empty() {
                    &self.text
                } else {
                    &self.value
                }
            }
        }
    )+};
}

preview_part!(llmprompts::Part, scripts::Part);

/// A previewed prompt as the one text the agent would get.
pub fn preview_text(parts: &[impl PreviewPart]) -> String {
    parts.iter().map(PreviewPart::shown).collect()
}

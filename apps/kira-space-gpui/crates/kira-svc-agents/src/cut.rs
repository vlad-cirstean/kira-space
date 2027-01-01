//! Text limits of hook messages and replies.

use std::borrow::Cow;

use kira_base::text::cut_to;

/// The most of an agent message a hook event carries.
pub const MAX_HOOK_MESSAGE_BYTES: usize = 200;
/// The most of the reply a Stop hook keeps for reading in full.
pub const MAX_REPLY_BYTES: usize = 32 << 10;

const ELLIPSIS: &str = "…";

pub fn truncate_message(text: &str) -> Cow<'_, str> {
    truncate_to(text, MAX_HOOK_MESSAGE_BYTES)
}

/// `text` in at most `limit` bytes; a cut text ends with `…`.
pub fn truncate_to(text: &str, limit: usize) -> Cow<'_, str> {
    cut_to(text, limit, ELLIPSIS)
}

/// The end of `text` in at most `limit` bytes, and how many bytes left the start.
pub fn keep_end(text: &str, limit: usize) -> (&str, usize) {
    let from = text.ceil_char_boundary(text.len().saturating_sub(limit));
    (&text[from..], from)
}

/// Whether [`truncate_to`] cut `text`: it ends with `…` within one character of `limit`.
pub fn was_cut(text: &str, limit: usize) -> bool {
    text.len() > limit.saturating_sub(4) && text.ends_with(ELLIPSIS)
}

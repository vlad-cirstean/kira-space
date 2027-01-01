//! Cuts of a text by bytes, never inside a character.

use std::borrow::Cow;

/// `text` in at most `limit` bytes. A cut text ends with `mark`, which counts towards the limit:
/// `"…"` for a text shown as cut, `""` for a plain cut.
pub fn cut_to<'a>(text: &'a str, limit: usize, mark: &str) -> Cow<'a, str> {
    if text.len() <= limit {
        return Cow::Borrowed(text);
    }
    let head = &text[..text.floor_char_boundary(limit.saturating_sub(mark.len()))];
    if mark.is_empty() {
        Cow::Borrowed(head)
    } else {
        Cow::Owned(format!("{head}{mark}"))
    }
}

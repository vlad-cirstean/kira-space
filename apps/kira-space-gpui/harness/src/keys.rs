//! Keystroke parsing for the automation hook and the test host.

use anyhow::{Result, anyhow};
use gpui::Keystroke;

/// A label for output and the keystroke to dispatch.
pub type Steps = Vec<(String, Keystroke)>;

/// One keystroke per character, so typing goes through the keymap and text input.
pub fn text(text: &str) -> Result<Steps> {
    text.chars()
        .map(|c| {
            let key = match c {
                ' ' => "space".to_owned(),
                c if c.is_ascii_uppercase() => format!("shift-{}", c.to_ascii_lowercase()),
                c => c.to_string(),
            };
            Ok((format!("text:{c}"), keystroke(&key)?))
        })
        .collect()
}

/// One keystroke, for example `ctrl-shift-z`.
pub fn keystroke(source: &str) -> Result<Keystroke> {
    // `parse` wants `'static`; a script holds a few dozen short strings.
    Keystroke::parse(Box::leak(source.to_owned().into_boxed_str()))
        .map_err(|e| anyhow!("keystroke {source:?}: {e}"))
}

//! Brackets and quotes pair as typed: a selection is wrapped, an opener brings its closer, a typed
//! closer steps over the one already there and Backspace takes an empty pair.

use std::ops::Range;

use gpui::{App, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _};
use gpui::{Styled as _, Window, div};
use gpui_base::input::InputBaseState;
use gpui_component::input::InputModeKind;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Edit {
    /// Text to put over a range first.
    pub replace: Option<(Range<usize>, String)>,
    /// The selection afterwards.
    pub selected: Range<usize>,
}

/// The closing half of a character that pairs.
pub fn closing(open: &str) -> Option<&'static str> {
    Some(match open {
        "(" => ")",
        "[" => "]",
        "{" => "}",
        "'" => "'",
        "\"" => "\"",
        "`" => "`",
        _ => return None,
    })
}

/// The typed character of a plain key press, with `backspace` named.
pub(super) fn typed_key(event: &KeyDownEvent) -> Option<&str> {
    let held = event.keystroke.modifiers;
    if held.control || held.alt || held.platform {
        return None;
    }
    match event.keystroke.key.as_str() {
        "backspace" => Some("backspace"),
        _ => event.keystroke.key_char.as_deref(),
    }
}

/// Puts `edit` into `input` and keeps the key from it.
pub(super) fn apply<M: InputModeKind>(
    input: &Entity<InputBaseState<M>>,
    edit: Edit,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |input, cx| {
        if let Some((range, text)) = edit.replace {
            input.set_selected_range(range, cx);
            input.replace(text, window, cx);
        }
        input.set_selected_range(edit.selected, cx);
    });
    window.prevent_default();
    cx.stop_propagation();
}

/// A plain field over `input`, where a bracket or quote typed over a selection wraps it. Nothing
/// else pairs: a code field offers that through `SuggestField`.
pub fn pair_wrapping<M: InputModeKind>(
    input: &Entity<InputBaseState<M>>,
    field: impl IntoElement,
) -> gpui::Div {
    let input = input.clone();
    div()
        .w_full()
        .min_w_0()
        .capture_key_down(move |event, window, cx| {
            let Some(key) = typed_key(event) else {
                return;
            };
            let state = input.read(cx);
            if state.selected_range().is_empty() {
                return;
            }
            if let Some(edit) = paired(&state.value(), state.selected_range(), key) {
                apply(&input, edit, window, cx);
            }
        })
        .child(field)
}

/// `None` leaves the key to the input.
pub(super) fn paired(value: &str, selected: Range<usize>, key: &str) -> Option<Edit> {
    let Range { start, end } = selected;
    if start != end {
        // All selected and retyped means replace, not wrap.
        if start == 0 && end == value.len() {
            return None;
        }
        let close = closing(key)?;
        let inner = value.get(start..end)?;
        return Some(Edit {
            replace: Some((start..end, format!("{key}{inner}{close}"))),
            selected: start + key.len()..end + key.len(),
        });
    }
    let before = value.get(..start)?.chars().next_back();
    let after = value.get(start..)?.chars().next();
    if key == "backspace" {
        let (before, after) = (before?, after?);
        let empty = closing(&before.to_string()).is_some_and(|c| c.starts_with(after));
        let from = start - before.len_utf8();
        return empty.then(|| Edit {
            replace: Some((from..start + after.len_utf8(), String::new())),
            selected: from..from,
        });
    }
    // Ahead of the opener rule: a quote is its own closer.
    let steps_over = matches!(key, ")" | "]" | "}" | "'" | "\"" | "`")
        && after.is_some_and(|c| key.starts_with(c));
    if steps_over {
        return Some(Edit {
            replace: None,
            selected: start + key.len()..start + key.len(),
        });
    }
    let close = closing(key)?;
    Some(Edit {
        replace: Some((start..start, format!("{key}{close}"))),
        selected: start + key.len()..start + key.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(value: &str, selected: Range<usize>, key: &str) -> Option<(String, Range<usize>)> {
        let edit = paired(value, selected, key)?;
        let mut out = value.to_owned();
        if let Some((range, text)) = edit.replace {
            out.replace_range(range, &text);
        }
        Some((out, edit.selected))
    }

    #[test]
    fn the_rules_do_not_fight_each_other() {
        assert_eq!(typed("a", 1..1, "("), Some(("a()".into(), 2..2)));
        assert_eq!(typed("a()", 2..2, ")"), Some(("a()".into(), 3..3)));
        assert_eq!(typed("''", 1..1, "'"), Some(("''".into(), 2..2)));
        assert_eq!(typed("x{}", 2..2, "backspace"), Some(("x".into(), 1..1)));
        assert_eq!(typed("x{y", 2..2, "backspace"), None);
        assert_eq!(typed("a b", 2..3, "["), Some(("a [b]".into(), 3..4)));
        assert_eq!(typed("ab", 0..2, "("), None);
        assert_eq!(typed("é", 2..2, "\""), Some(("é\"\"".into(), 3..3)));
    }
}

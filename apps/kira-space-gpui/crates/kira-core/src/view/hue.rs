//! Colour names a record stores (a tab's rail, a menu swatch), as tokens.

use kira_ui::tokens::{Colour, colours};

/// The token of a stored colour name; `None` for `none` and a name the tokens lack.
pub fn hue(name: &str) -> Option<Colour> {
    // Old records: the web maps these three the same way (`LEGACY` in `packages/theme`).
    let name = match name {
        "olive" => "lime",
        "cyan" => "sky",
        "indigo" => "blue",
        other => other,
    };
    Some(match name {
        "red" => colours::HUE_RED,
        "orange" => colours::HUE_ORANGE,
        "amber" => colours::HUE_AMBER,
        "lime" => colours::HUE_LIME,
        "green" => colours::HUE_GREEN,
        "teal" => colours::HUE_TEAL,
        "sky" => colours::HUE_SKY,
        "blue" => colours::HUE_BLUE,
        "violet" => colours::HUE_VIOLET,
        "magenta" => colours::HUE_MAGENTA,
        "grey" => colours::HUE_GREY,
        _ => return None,
    })
}

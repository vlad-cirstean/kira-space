//! Colour names a record stores (a tab's rail, a menu swatch), as tokens.

use kira_ui::controls::Hue;
use kira_ui::tokens::{Colour, colours};

/// Old records: the web maps these three the same way (`LEGACY` in `packages/theme`).
pub(crate) fn current(name: &str) -> &str {
    match name {
        "olive" => "lime",
        "cyan" => "sky",
        "indigo" => "blue",
        other => other,
    }
}

/// The band fill of a stored colour name, at rest and under the pointer.
pub fn band(name: &str) -> Option<(Colour, Colour)> {
    Hue::from_name(current(name)).map(Hue::bands)
}

/// The token of a stored colour name; `None` for `none` and a name the tokens lack.
pub fn hue(name: &str) -> Option<Colour> {
    Some(match current(name) {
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

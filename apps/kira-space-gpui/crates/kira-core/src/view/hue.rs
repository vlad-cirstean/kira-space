//! Colour names a record stores (a tab's rail, a menu swatch), as tokens.

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::common;
use kira_ui::controls::Hue;
use kira_ui::tokens::{Colour, colours};
use kira_wire::adewire::Board;

/// The colours a picker offers, in order.
pub const CHOICES: [&str; 12] = [
    "none", "red", "orange", "amber", "lime", "green", "teal", "sky", "blue", "violet", "magenta",
    "grey",
];

/// The catalog name of a stored colour.
pub fn label(name: &str) -> Message {
    match current(name) {
        "red" => common::COLOUR_RED_LABEL,
        "orange" => common::COLOUR_ORANGE_LABEL,
        "amber" => common::COLOUR_AMBER_LABEL,
        "lime" => common::COLOUR_LIME_LABEL,
        "green" => common::COLOUR_GREEN_LABEL,
        "teal" => common::COLOUR_TEAL_LABEL,
        "sky" => common::COLOUR_SKY_LABEL,
        "blue" => common::COLOUR_BLUE_LABEL,
        "violet" => common::COLOUR_VIOLET_LABEL,
        "magenta" => common::COLOUR_MAGENTA_LABEL,
        "grey" => common::COLOUR_GREY_LABEL,
        _ => common::FIELD_NO_COLOUR_LABEL,
    }
}

/// Old records: the web maps these three the same way (`LEGACY` in `packages/theme`).
pub(crate) fn current(name: &str) -> &str {
    match name {
        "olive" => "lime",
        "cyan" => "sky",
        "indigo" => "blue",
        other => other,
    }
}

/// The hue a stored colour name paints as; empty when it paints none.
pub fn resolved(name: &str) -> &str {
    let name = current(name);
    if Hue::from_name(name).is_some() {
        name
    } else {
        ""
    }
}

/// The band fill of a stored colour name, at rest and under the pointer.
pub fn band(name: &str) -> Option<(Colour, Colour)> {
    Hue::from_name(current(name)).map(Hue::bands)
}

/// What a swatch paints: the band its owner wears, or the hue of a name without one.
pub(crate) fn dot(name: &str) -> Option<Colour> {
    band(name).map(|(rest, _)| rest).or_else(|| hue(name))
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

/// The colour name of a task's stored slot.
pub fn hue_name(slot: i64) -> &'static str {
    const NAMES: [&str; 10] = [
        "red", "teal", "amber", "violet", "blue", "orange", "magenta", "green", "lime", "sky",
    ];
    NAMES[usize::try_from(slot.rem_euclid(10)).unwrap_or_default()]
}

/// The title and hue name a live task's window wears: its own title, else its issue key, else
/// its first branch, else `untitled`. `None` for an archived or unknown task.
pub fn task_face(board: &Board, task_id: &str, untitled: &str) -> Option<(String, &'static str)> {
    let task = board.tasks.iter().find(|t| t.id == task_id)?;
    let first = task.branch_ids.first();
    let branch = board
        .branches
        .iter()
        .find(|b| Some(&b.id) == first)
        .map(|b| b.name.as_str());
    let title = [
        Some(task.title.as_str()),
        task.jira.as_ref().map(|j| j.key.as_str()),
        branch,
    ]
    .into_iter()
    .flatten()
    .find(|text| !text.is_empty())
    .unwrap_or(untitled);
    Some((title.to_owned(), hue_name(task.color)))
}

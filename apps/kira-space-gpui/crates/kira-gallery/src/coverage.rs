//! Fails when a public widget of `kira-ui` has no gallery entry.
//!
//! A widget is a lowercase name re-exported by a family's `mod.rs` (its builder), or a struct that
//! is a view of its own. An entry is a call of the builder in a gallery page.

const MODS: [(&str, &str); 8] = [
    (
        "controls",
        include_str!("../../kira-ui/src/controls/mod.rs"),
    ),
    ("forms", include_str!("../../kira-ui/src/forms/mod.rs")),
    ("overlay", include_str!("../../kira-ui/src/overlay/mod.rs")),
    ("list", include_str!("../../kira-ui/src/list/mod.rs")),
    ("tree", include_str!("../../kira-ui/src/tree/mod.rs")),
    ("picker", include_str!("../../kira-ui/src/picker/mod.rs")),
    ("panel", include_str!("../../kira-ui/src/panel/mod.rs")),
    ("log", include_str!("../../kira-ui/src/log/mod.rs")),
];

const PAGES: [&str; 5] = [
    include_str!("../../kira-ui/src/gallery/controls.rs"),
    include_str!("../../kira-ui/src/gallery/forms.rs"),
    include_str!("../../kira-ui/src/gallery/overlay.rs"),
    include_str!("../../kira-ui/src/gallery/lists.rs"),
    include_str!("../../kira-ui/src/gallery/panels.rs"),
];

/// Re-exported functions that are not widgets, each with why.
const NOT_WIDGETS: [(&str, &str); 55] = [
    ("press", "the face of a pressed thing, added to an element"),
    ("radio_press", "press of one radio, under the radio widgets"),
    (
        "pointer_press",
        "the click half of a press, added to any element",
    ),
    ("split_press", "a press whose pointer and keys differ"),
    (
        "popup_token",
        "token a popup the library does not register holds",
    ),
    ("raised", "draws a child in its order over the page"),
    (
        "press_at",
        "press behaviour handed the pressed box's bounds",
    ),
    (
        "split_button_at",
        "split_button handing its chevron's bounds to the menu",
    ),
    ("toggle_button_tipped", "toggle_button under a hover card"),
    ("error_block", "error_text of one message"),
    ("sync_value", "writes a model's value into an input"),
    ("view_checkbox", "form_checkbox writing into a view"),
    (
        "edge_scroll",
        "scrolls a list while a drag is near its edge",
    ),
    ("focus_for", "focus handle lookup for a press target"),
    (
        "closing",
        "bracket and quote table of a field and the editor",
    ),
    ("rank", "suggestion ranking"),
    ("pressable", "press behaviour added to any element"),
    (
        "measured",
        "records the bounds of its child for a menu under it",
    ),
    (
        "row_editor",
        "keeps the press on a row's inline editor off the row",
    ),
    ("row_press", "the click of a row, added to a part of it"),
    ("delayed", "timing rule of the spinner"),
    ("tint", "colour helper"),
    ("navigate", "key table of a list"),
    ("is_menu_key", "the key test of row_menu"),
    ("field_error", "error_text under a test id"),
    ("failure_words", "toned words named for a failure"),
    ("flatten", "tree rows from nodes"),
    ("reveal", "tree path expansion"),
    ("drop_slot", "reorder arithmetic"),
    ("landing", "reorder arithmetic"),
    ("move_key", "reorder arithmetic"),
    ("rank_options", "picker ranking"),
    ("sectionize", "picker grouping"),
    ("step_tab", "tab key arithmetic"),
    ("parse_ansi", "log text parser"),
    ("log_level_of", "log text parser"),
    ("tooltip", "hover attachment, drawn through tooltip_card"),
    ("tooltip_of", "hover attachment of a prepared tooltip_card"),
    ("named_colour_chip", "colour_chip under a caller's test id"),
    ("module_start", "empty_state laid out from the top"),
    ("pair_wrapping", "bracket pairing wrapped around a field"),
    ("pick_select", "form_select over picks at the app's size"),
    (
        "inline_picker",
        "box that draws a caller's picker open in a page",
    ),
    ("bounds_probe", "measured for a box that cannot be wrapped"),
    ("double_press", "double-click added to any element"),
    ("is_popup_key", "the key test that opens a popup"),
    ("pointer_menu", "right click added to any element"),
    ("reorder_step", "reorder keys"),
    ("narrow", "suggestion filtering"),
    ("tooltip_below", "hover attachment under its trigger"),
    ("on_reset", "double-click reset added to a grip"),
    (
        "drag_fill",
        "drag paint of a grip, drawn through resize_grip",
    ),
    (
        "inner_press",
        "click of a part of a pressable row, kept off the row",
    ),
    (
        "find_row",
        "band of a find bar's row, drawn through find_bar",
    ),
    (
        "panel_popover",
        "picker popover over a host's own body, drawn through picker_popover",
    ),
];

/// Views that are structs with their own state, so no builder fn names them.
const STRUCT_WIDGETS: [&str; 1] = ["InlineEdit"];

/// Whether `pages` calls `path` as a free path, not as a method or the tail of a longer name.
fn calls(pages: &str, path: &str) -> bool {
    pages.match_indices(&format!("{path}(")).any(|(at, _)| {
        !pages[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
    })
}

fn exports(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_use = false;
    for line in source.lines() {
        if line.starts_with("pub use ") {
            in_use = true;
        }
        if in_use {
            let body = line.trim_start_matches("pub use ");
            for part in body.split(['{', '}', ',', ';', ' ']) {
                let name = part.rsplit("::").next().unwrap_or(part);
                if name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                    && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                    && !matches!(name, "pub" | "use" | "crate" | "self" | "super" | "as")
                {
                    names.push(name.to_owned());
                }
            }
            if line.ends_with(';') {
                in_use = false;
            }
        }
    }
    names
}

#[test]
fn every_public_widget_has_a_gallery_entry() {
    let pages = PAGES.concat();
    let mut missing = Vec::new();
    for (family, source) in MODS {
        for name in exports(source) {
            if NOT_WIDGETS.iter().any(|(skip, _)| *skip == name) {
                continue;
            }
            if !calls(&pages, &name) {
                missing.push(format!("{family}::{name}"));
            }
        }
    }
    for name in STRUCT_WIDGETS {
        if !calls(&pages, &format!("{name}::new")) {
            missing.push(name.to_owned());
        }
    }
    assert!(
        missing.is_empty(),
        "public widgets without a gallery entry: {}",
        missing.join(", ")
    );
}

#[test]
fn skipped_names_are_exported() {
    let all: Vec<String> = MODS.iter().flat_map(|(_, s)| exports(s)).collect();
    for (name, why) in NOT_WIDGETS {
        assert!(
            all.iter().any(|n| n == name),
            "{name} ({why}) is no longer exported: drop it from NOT_WIDGETS"
        );
    }
}

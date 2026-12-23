//! Maps the tokens onto `gpui-component`'s dark theme.

use std::rc::Rc;

use gpui::{App, SharedString};
use gpui_component::theme::{Theme, ThemeConfig, ThemeMode};

use crate::tokens::{Colour, colours, lengths};

const UI_FONT: &str = "Inter";
const MONO_FONT: &str = "JetBrains Mono";

fn hex(colour: Colour) -> Option<SharedString> {
    Some(colour.hex().into())
}

/// The dark theme config with the token sizes, before fonts and colours.
pub fn dark_config(font_size: f32, radius_sm: f32, radius: f32) -> ThemeConfig {
    let mut config = ThemeConfig::default();
    config.name = "kira-dark".into();
    config.mode = ThemeMode::Dark;
    config.font_size = Some(font_size);
    config.mono_font_size = Some(font_size);
    config.radius = Some(radius_sm as usize);
    config.radius_lg = Some(radius as usize);
    config
}

/// Puts the app's two font families into `config` where the system has them. Returns the families
/// it lacks.
pub fn set_fonts(config: &mut ThemeConfig, cx: &App) -> Vec<&'static str> {
    let fonts = cx.text_system().all_font_names();
    let mut missing = Vec::new();
    for (family, slot) in [
        (UI_FONT, &mut config.font_family),
        (MONO_FONT, &mut config.mono_font_family),
    ] {
        if fonts.iter().any(|f| f == family) {
            *slot = Some(family.into());
        } else {
            missing.push(family);
        }
    }
    missing
}

/// Switches the app to the token theme. Call after `gpui_component::init` and after the fonts are
/// added.
pub fn apply(cx: &mut App) {
    let mut config = dark_config(lengths::FONT_SIZE, lengths::RADIUS_SM, lengths::RADIUS);

    set_fonts(&mut config, cx);

    let c = &mut config.colors;
    c.background = hex(colours::BG);
    c.foreground = hex(colours::FG);
    c.border = hex(colours::BORDER);
    c.input = hex(colours::BORDER);
    c.muted_foreground = hex(colours::FG_MUTED);
    c.primary = hex(colours::ACCENT);
    c.primary_hover = hex(colours::ACCENT_HOVER);
    c.primary_foreground = hex(colours::ACCENT_FG);
    c.popover = hex(colours::BG_ELEVATED);
    c.table_head = hex(colours::BG_ELEVATED);
    c.title_bar = hex(colours::BG_CHROME);
    c.status_bar = hex(colours::BG_CHROME);
    c.sidebar = hex(colours::BG_CHROME);
    c.accent = hex(colours::BG_INPUT);
    c.list_hover = hex(colours::BG_INPUT);
    c.table_hover = hex(colours::BG_INPUT);
    c.list_active = hex(colours::SELECT);
    c.table_active = hex(colours::SELECT);
    c.table_active_border = hex(colours::SELECT_EDGE);
    c.table_row_border = hex(colours::BORDER);
    c.selection = hex(colours::SELECT_TEXT);
    c.ring = hex(colours::FOCUS);
    c.caret = hex(colours::FG);
    c.danger = hex(colours::ERROR);
    c.warning = hex(colours::WARN);
    c.success = hex(colours::OK);
    c.info = hex(colours::INFO);
    c.scrollbar_thumb = hex(colours::SCROLLBAR);
    c.scrollbar_thumb_hover = hex(colours::SCROLLBAR_HOVER);

    // `init` leaves light mode on; `change` reloads the mode from `dark_theme`.
    Theme::global_mut(cx).dark_theme = Rc::new(config);
    Theme::change(ThemeMode::Dark, None, cx);
}

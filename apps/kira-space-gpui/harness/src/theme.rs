use std::rc::Rc;

use gpui::{App, SharedString};
use gpui_component::theme::{Theme, ThemeConfig, ThemeMode};

use crate::tokens::Tokens;

const UI_FONT: &str = "Inter";
const MONO_FONT: &str = "JetBrains Mono";

/// Maps app tokens onto `gpui-component`'s dark theme and switches to it.
pub(crate) fn apply(tokens: &Tokens, cx: &mut App) {
    let t = |name: &str| Some(SharedString::from(tokens.hex(name)));
    let mut config = ThemeConfig::default();
    config.name = "kira-dark".into();
    config.mode = ThemeMode::Dark;
    config.font_size = Some(tokens.px("font-size"));
    config.mono_font_size = Some(tokens.px("font-size"));
    config.radius = Some(tokens.px("radius-sm") as usize);
    config.radius_lg = Some(tokens.px("radius") as usize);

    let fonts = cx.text_system().all_font_names();
    let has = |family: &str| fonts.iter().any(|f| f == family);
    if has(UI_FONT) {
        config.font_family = Some(UI_FONT.into());
    } else {
        eprintln!("harness: font {UI_FONT} not installed, using the system font");
    }
    if has(MONO_FONT) {
        config.mono_font_family = Some(MONO_FONT.into());
    } else {
        eprintln!("harness: font {MONO_FONT} not installed, using the system font");
    }

    let c = &mut config.colors;
    c.background = t("bg");
    c.foreground = t("fg");
    c.border = t("border");
    c.input = t("border");
    c.muted_foreground = t("fg-muted");
    c.primary = t("accent");
    c.primary_hover = t("accent-hover");
    c.primary_foreground = t("accent-fg");
    c.popover = t("bg-elevated");
    c.table_head = t("bg-elevated");
    c.title_bar = t("bg-chrome");
    c.status_bar = t("bg-chrome");
    c.sidebar = t("bg-chrome");
    c.accent = t("bg-input");
    c.list_hover = t("bg-input");
    // The X server parks its pointer mid-screen, so a shot would show one hovered row; the web
    // capture moves its mouse away for the same reason.
    c.table_hover = if std::env::var_os("KIRA_POC_NO_HOVER").is_some() {
        t("bg")
    } else {
        t("bg-input")
    };
    c.list_active = t("select");
    c.table_active = t("select");
    c.table_active_border = t("select-edge");
    c.table_row_border = t("border");
    c.selection = t("select-text");
    c.ring = t("focus");
    c.caret = t("fg");
    c.danger = t("error");
    c.warning = t("warn");
    c.success = t("ok");
    c.info = t("info");
    c.scrollbar_thumb = t("scrollbar");
    c.scrollbar_thumb_hover = t("scrollbar-hover");

    // `init` leaves light mode on; change() reloads the mode from `dark_theme`.
    Theme::global_mut(cx).dark_theme = Rc::new(config);
    Theme::change(ThemeMode::Dark, None, cx);
}

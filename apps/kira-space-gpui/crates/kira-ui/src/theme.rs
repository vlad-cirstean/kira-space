//! Maps the tokens onto `gpui-component`'s dark theme.

use std::rc::Rc;

use gpui::{AnyView, App, AppContext as _, Context, SharedString, Styled as _, Window, relative};
use gpui_component::Root;
use gpui_component::highlighter::HighlightThemeStyle;
use gpui_component::theme::{Theme, ThemeConfig, ThemeMode};
use serde_json::json;

use crate::overlay::chord_latch::ReleaseWatch;
use crate::scale::BODY_LINE;
use crate::style::Density;
use crate::tokens::{Colour, colours, lengths, monaco};

pub(crate) const UI_FONT: &str = "Inter";
const MONO_FONT: &str = crate::style::BUNDLED_MONO;
/// The web editor's colour of a JSON value: its dark base theme's, not a token.
const JSON_LITERAL: &str = "#ce9178";

fn hex(colour: Colour) -> Option<SharedString> {
    Some(colour.hex().into())
}

/// The root of a window holding `view`. Text takes the web's line height, not gpui's golden ratio,
/// in the view and in every layer over it.
pub fn window_root(view: impl Into<AnyView>, window: &mut Window, cx: &mut Context<Root>) -> Root {
    let view = view.into();
    let watched = cx.new(|cx| ReleaseWatch::new(view, window, cx));
    Root::new(watched, window, cx).line_height(relative(BODY_LINE))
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

/// `--kira-syntax-*` and the editor surface, as the web's Monaco theme maps them. Without it
/// gpui-component keeps its light highlight theme under the dark app.
pub fn highlight_style() -> Result<HighlightThemeStyle, serde_json::Error> {
    let c = |colour: Colour| json!({ "color": colour.hex() });
    serde_json::from_value(json!({
        "editor.background": colours::BG.hex(),
        "editor.foreground": colours::FG.hex(),
        "editor.gutter.background": colours::BG.hex(),
        "editor.active_line.background": colours::BG_INPUT.hex(),
        "editor.line_number": colours::FG_MUTED.hex(),
        "editor.active_line_number": colours::FG.hex(),
        "syntax": {
            "attribute": c(colours::SYNTAX_ATTRIBUTE),
            "boolean": c(colours::SYNTAX_KEYWORD),
            "comment": c(colours::SYNTAX_COMMENT),
            "comment.doc": c(colours::SYNTAX_COMMENT),
            "constant": c(colours::SYNTAX_KEYWORD),
            "function": c(colours::SYNTAX_FUNCTION),
            "keyword": c(colours::SYNTAX_KEYWORD),
            "label": { "color": JSON_LITERAL },
            "number": c(colours::SYNTAX_NUMBER),
            "operator": c(colours::SYNTAX_OPERATOR),
            "preproc": c(colours::SYNTAX_META),
            "property": c(colours::SYNTAX_NAME),
            "punctuation": c(colours::SYNTAX_PUNCTUATION),
            // Monaco draws a Markdown heading whole, markers included, as a keyword.
            "punctuation.special": c(colours::SYNTAX_KEYWORD),
            "string": c(colours::SYNTAX_STRING),
            "string.escape": c(colours::SYNTAX_STRING),
            "string.special": c(colours::SYNTAX_STRING),
            "tag": c(colours::SYNTAX_TAG),
            "title": c(colours::SYNTAX_KEYWORD),
            "type": c(colours::SYNTAX_NAME),
            "variable": c(colours::SYNTAX_NAME),
            "variant": c(monaco::JSON_KEY),
        },
    }))
}

/// Switches the app to the token theme. Call after `gpui_component::init` and after the fonts are
/// added.
pub fn apply(cx: &mut App) {
    crate::style::reset_appearance();
    let mut config = dark_config(lengths::FONT_SIZE, lengths::RADIUS_SM, lengths::RADIUS);

    set_fonts(&mut config, cx);
    // Constant input; the test below proves that it parses.
    config.highlight = highlight_style().ok();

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

/// Takes the Appearance font size: the type scale, the body and code text, and every window.
pub fn set_font_size(size: f32, cx: &mut App) {
    // A host with no component theme (a bare store test) has the type scale alone.
    if !crate::style::set_font_size(size) || !cx.has_global::<Theme>() {
        return;
    }
    retheme(cx, |config| {
        config.font_size = Some(size);
        config.mono_font_size = Some(size);
    });
}

/// Takes the Appearance data font stack: data text, editors, diffs, logs and the code face.
pub fn set_data_font(stack: &str, cx: &mut App) {
    let Some(family) = crate::style::set_data_stack(stack, cx) else {
        return;
    };
    if cx.has_global::<Theme>() {
        retheme(cx, |config| config.mono_font_family = Some(family));
    }
}

/// Takes the Appearance row density.
pub fn set_density(density: Density, cx: &mut App) {
    if crate::style::set_density(density) {
        cx.refresh_windows();
    }
}

/// Takes the Appearance word wrap.
pub fn set_word_wrap(wrap: bool, cx: &mut App) {
    if crate::style::set_word_wrap(wrap) {
        cx.refresh_windows();
    }
}

fn retheme(cx: &mut App, change: impl FnOnce(&mut ThemeConfig)) {
    let theme = Theme::global_mut(cx);
    let mut config = (*theme.dark_theme).clone();
    change(&mut config);
    theme.dark_theme = Rc::new(config);
    Theme::change(ThemeMode::Dark, None, cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use gpui_component::theme::{Theme, ThemeMode};

    use crate::tokens::colours;

    /// The editor, the diff view and `EditorLanguage::highlights` all read this theme.
    #[gpui::test]
    fn code_takes_the_dark_token_colours(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            super::apply(cx);
            let theme = &Theme::global(cx).highlight_theme;
            assert_eq!(theme.appearance, ThemeMode::Dark);
            let surface = &theme.style;
            for (got, token) in [
                (surface.editor_background, colours::BG),
                (surface.editor_gutter_background, colours::BG),
                (surface.editor_active_line, colours::BG_INPUT),
                (surface.editor_foreground, colours::FG),
                (surface.editor_line_number, colours::FG_MUTED),
            ] {
                assert_eq!(got, Some(token.hsla()));
            }
            for (name, token) in [
                ("keyword", colours::SYNTAX_KEYWORD),
                ("function", colours::SYNTAX_FUNCTION),
                ("variable", colours::SYNTAX_NAME),
                ("property", colours::SYNTAX_NAME),
                ("type", colours::SYNTAX_NAME),
                ("number", colours::SYNTAX_NUMBER),
                ("string", colours::SYNTAX_STRING),
            ] {
                let colour = theme.style.syntax.style(name).and_then(|s| s.color);
                assert_eq!(colour, Some(token.hsla()), "{name}");
            }
        });
    }
}

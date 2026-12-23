//! Cell colours: the model's colour names against the theme and `kira_ui::ansi`.

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use gpui::Rgba;
use kira_ui::ansi::{channels, indexed};

/// A resolved cell colour.
type Ink = Rgba;

#[derive(Clone, Copy)]
pub(crate) struct Theme {
    pub foreground: Rgba,
    pub background: Rgba,
    pub selection: Rgba,
}

fn resolve(color: Color, overrides: &Colors, theme: &Theme, bright: bool) -> Ink {
    let index = match color {
        Color::Spec(c) => return channels((c.r, c.g, c.b)),
        Color::Indexed(i) => usize::from(i) + if bright && i < 8 { 8 } else { 0 },
        Color::Named(n) => n as usize + if bright && (n as usize) < 8 { 8 } else { 0 },
    };
    if let Some(c) = overrides[index] {
        return channels((c.r, c.g, c.b));
    }
    match color {
        Color::Named(NamedColor::Background) => theme.background,
        Color::Named(n) if n as usize >= 256 => theme.foreground,
        _ => channels(indexed(index)),
    }
}

/// Foreground and background of one cell; no background means the terminal's own.
pub(crate) fn cell(
    fg: Color,
    bg: Color,
    flags: Flags,
    overrides: &Colors,
    theme: &Theme,
) -> (Rgba, Option<Rgba>) {
    let mut front = resolve(fg, overrides, theme, flags.contains(Flags::BOLD));
    let back = resolve(bg, overrides, theme, false);
    let mut back = (bg != Color::Named(NamedColor::Background)).then_some(back);
    if flags.contains(Flags::INVERSE) {
        let swapped = back.unwrap_or(theme.background);
        back = Some(front);
        front = swapped;
    }
    if flags.contains(Flags::DIM) {
        front.a *= 0.5;
    }
    if flags.contains(Flags::HIDDEN) {
        front.a = 0.0;
    }
    (front, back)
}

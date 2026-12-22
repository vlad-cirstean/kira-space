//! Cell colours. The sixteen ANSI colours are xterm.js's defaults, which the web renderer keeps.

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use gpui::Rgba;

const ANSI: [u32; 16] = [
    0x2e3436, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf, 0x555753,
    0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
];
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

#[derive(Clone, Copy)]
pub(crate) struct Theme {
    pub foreground: Rgba,
    pub background: Rgba,
    pub selection: Rgba,
}

fn split(v: u32) -> (u8, u8, u8) {
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Index of the 256-colour table.
pub(crate) fn rgb(index: usize) -> (u8, u8, u8) {
    match index {
        0..16 => split(ANSI[index]),
        16..232 => {
            let i = index - 16;
            (CUBE[i / 36], CUBE[i / 6 % 6], CUBE[i % 6])
        }
        232..256 => {
            let v = 8 + 10 * (index - 232) as u8;
            (v, v, v)
        }
        _ => (0xcc, 0xcc, 0xcc),
    }
}

fn rgba((r, g, b): (u8, u8, u8)) -> Rgba {
    gpui::rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

fn resolve(color: Color, overrides: &Colors, theme: &Theme, bright: bool) -> Rgba {
    let index = match color {
        Color::Spec(c) => return rgba((c.r, c.g, c.b)),
        Color::Indexed(i) => usize::from(i) + if bright && i < 8 { 8 } else { 0 },
        Color::Named(n) => n as usize + if bright && (n as usize) < 8 { 8 } else { 0 },
    };
    if let Some(c) = overrides[index] {
        return rgba((c.r, c.g, c.b));
    }
    match color {
        Color::Named(NamedColor::Background) => theme.background,
        Color::Named(n) if n as usize >= 256 => theme.foreground,
        _ => rgba(rgb(index)),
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

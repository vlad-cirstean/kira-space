//! The terminal's indexed colours. The sixteen ANSI colours are xterm.js's defaults, which the web
//! renderer keeps.

use gpui::Rgba;

const ANSI: [u32; 16] = [
    0x2e3436, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf, 0x555753,
    0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
];
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn split(v: u32) -> (u8, u8, u8) {
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Index of the 256-colour table.
pub fn indexed(index: usize) -> (u8, u8, u8) {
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

/// A colour a program named by its channels.
pub fn channels((r, g, b): (u8, u8, u8)) -> Rgba {
    gpui::rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

//! Design tokens of `packages/theme/src/tokens.css`, one constant each, generated at build time.
//! Colours, lengths and times are the file's defaults; a name the file lacks does not compile.

use gpui::Hsla;

/// An sRGB colour with alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colour {
    rgb: u32,
    alpha: f32,
}

impl Colour {
    pub const fn new(rgb: u32, alpha: f32) -> Self {
        Self { rgb, alpha }
    }

    pub fn hsla(self) -> Hsla {
        let mut colour: Hsla = gpui::rgb(self.rgb).into();
        colour.a = self.alpha;
        colour
    }

    /// `#rrggbb`, or `#rrggbbaa` when not opaque: what `ThemeConfig` takes.
    pub fn hex(self) -> String {
        if self.alpha < 1.0 {
            format!(
                "#{:06x}{:02x}",
                self.rgb,
                (self.alpha * 255.0).round() as u8
            )
        } else {
            format!("#{:06x}", self.rgb)
        }
    }
}

impl From<Colour> for Hsla {
    fn from(colour: Colour) -> Self {
        colour.hsla()
    }
}

include!(concat!(env!("OUT_DIR"), "/tokens.rs"));

/// A scannable code keeps these in every theme.
pub const QR_PAPER: Colour = Colour::new(0x00ff_ffff, 1.0);
pub const QR_INK: Colour = Colour::new(0, 1.0);

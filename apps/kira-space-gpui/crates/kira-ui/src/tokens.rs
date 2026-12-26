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

    /// The same colour with its alpha times `by`.
    #[must_use]
    pub fn alpha_times(self, by: f32) -> Self {
        Self::new(self.rgb, (self.alpha * by).min(1.0))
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

/// The colours the web's Monaco draws that are no token: its dark base theme's for SQL's built-in
/// functions and operators, and its bracket pair colourisation by nesting depth.
pub mod monaco {
    use super::Colour;

    /// The web editor's JSON key: its dark base theme's, not a token.
    pub const JSON_KEY: Colour = Colour::new(0x009c_dcfe, 1.0);
    pub const SQL_PREDEFINED: Colour = Colour::new(0x00ff_00ff, 1.0);
    pub const SQL_OPERATOR: Colour = Colour::new(0x0077_8899, 1.0);
    /// Repeats from the fourth depth on.
    pub const BRACKET_DEPTH: [Colour; 3] = [
        Colour::new(0x00ff_d700, 1.0),
        Colour::new(0x00da_70d6, 1.0),
        Colour::new(0x0017_9fff, 1.0),
    ];
    pub const BRACKET_UNEXPECTED: Colour = Colour::new(0x00ff_1212, 0.8);
    /// The completion menu's kind glyphs; the other kinds take the text's colour.
    pub const SYMBOL_VARIABLE: Colour = Colour::new(0x0075_beff, 1.0);
    pub const SYMBOL_METHOD: Colour = Colour::new(0x00b1_80d7, 1.0);
    pub const SYMBOL_CLASS: Colour = Colour::new(0x00ee_9d28, 1.0);
}

/// A scannable code keeps these in every theme.
pub const QR_PAPER: Colour = Colour::new(0x00ff_ffff, 1.0);
pub const QR_INK: Colour = Colour::new(0, 1.0);

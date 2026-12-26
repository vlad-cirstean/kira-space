//! Status tones and the one alpha tint of a token colour.

use gpui::Hsla;
use gpui::SharedString;

use crate::tokens::{Colour, colours};

/// A status tone: `ok`, `warn`, `error`, `info`, `muted`, `state-on`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tone {
    Ok,
    Warn,
    Error,
    Info,
    #[default]
    Muted,
    StateOn,
}

impl Tone {
    pub fn colour(self) -> Colour {
        match self {
            Self::Ok => colours::OK,
            Self::Warn => colours::WARN,
            Self::Error => colours::ERROR,
            Self::Info => colours::INFO,
            Self::Muted => colours::FG_SUBTLE,
            Self::StateOn => colours::STATE_ON,
        }
    }

    /// The value of `data-tone`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Error => "error",
            Self::Info => "info",
            Self::Muted => "muted",
            Self::StateOn => "state-on",
        }
    }
}

/// The share of a tone a tinted fill keeps: the web's `/15` classes.
pub const TINT: f32 = 0.15;

/// `colour` at `alpha` as a fill. A colour, not element opacity: the record reads it as drawn.
pub fn tint(colour: Colour, alpha: f32) -> Hsla {
    let mut hsla = colour.hsla();
    hsla.a *= alpha;
    hsla
}

/// The font of a value that came from data: the Appearance data font, read where it is converted
/// to a family name.
pub const DATA_FONT: DataFont = DataFont;

/// The type of [`DATA_FONT`].
#[derive(Clone, Copy, Debug)]
pub struct DataFont;

impl From<DataFont> for SharedString {
    fn from(_: DataFont) -> Self {
        crate::style::data_font()
    }
}

//! The cell value editor's rules: what a value is, whether it parses, and how it re-encodes.

mod binary;
mod calendar;
mod detect;
mod format;
mod generate;
mod timestamp;
mod validate;

pub use binary::{decode_to_text, encode_from_text};
pub use calendar::{DateParts, DayCell, date_parts, day_cells, instant_of};
pub use detect::{DetectInput, Guess, describe_value, detect};
pub use format::{CellFormat, FORMAT_GROUPS, beautify_for};
pub use generate::Generator;
pub use timestamp::{
    Shape, ShapeKind, Zone, encode_timestamp, from_editable, iso_utc, local_text, parse_timestamp,
    to_editable, utc_text,
};
pub use validate::{FormatProblem, validate};

use kira_i18n::Arg;
use kira_i18n::message::Message;

/// A catalog message with its arguments, for the view to translate.
#[derive(Clone, Debug)]
pub struct Note {
    pub message: Message,
    pub params: Vec<(&'static str, Arg)>,
}

impl Note {
    fn new(message: Message) -> Self {
        Self {
            message,
            params: Vec::new(),
        }
    }

    fn with(mut self, name: &'static str, value: impl Into<Arg>) -> Self {
        self.params.push((name, value.into()));
        self
    }
}

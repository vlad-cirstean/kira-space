//! Reindents JSON, XML and Mongo shell literals as typed: values keep their source text, so nothing
//! is parsed into numbers and printed again.

mod json;
pub mod shell;
#[cfg(test)]
mod tests;
mod xml;

pub use json::{indent_json, json, pretty_json, scan_json};
pub use xml::{is_xml, xml};

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;

use crate::sql::Reason;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Indented,
    Compact,
}

/// The offset shown to a person, in UTF-16 units as the web counts.
pub fn shown_offset(text: &str, byte: usize) -> usize {
    text.get(..byte).unwrap_or(text).encode_utf16().count()
}

fn reason(message: Message, params: &[(&'static str, &str)]) -> Reason {
    Reason {
        message,
        params: params
            .iter()
            .map(|&(name, value)| (name, value.into()))
            .collect(),
    }
}

/// A Mongo shell literal reindented or minified, keys double quoted.
pub fn shell(text: &str, mode: Mode) -> Result<String, Reason> {
    shell::reindent(text, mode).map_err(|at| {
        reason(
            studio::BEAUTIFY_INVALID_DOCUMENT_ERROR,
            &[("offset", &shown_offset(text, at).to_string())],
        )
    })
}

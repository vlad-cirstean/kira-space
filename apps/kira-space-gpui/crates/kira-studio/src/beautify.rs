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

/// The longest output, about where the web's engine refuses to build a string.
const MAX_OUTPUT: usize = 1 << 29;

/// Two spaces per level, in pieces.
fn indent(depth: usize, out: &mut impl FnMut(&str)) {
    const SPACES: &str = "                                                                ";
    let mut left = depth * 2;
    while left > 0 {
        let take = left.min(SPACES.len());
        out(&SPACES[..take]);
        left -= take;
    }
}

/// `print` run twice: sized, then written, so output past `MAX_OUTPUT` is refused unallocated.
fn bounded(print: impl Fn(&mut dyn FnMut(&str))) -> Result<String, Reason> {
    let mut len = 0usize;
    print(&mut |piece| len = len.saturating_add(piece.len()));
    if len > MAX_OUTPUT {
        return Err(reason(studio::BEAUTIFY_NESTED_TOO_DEEP_ERROR, &[]));
    }
    let mut out = String::with_capacity(len);
    print(&mut |piece| out.push_str(piece));
    Ok(out)
}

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

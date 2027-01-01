//! Strict JSON by tokens, offsets as `jsonc-parser` reports them. Values keep their source text:
//! the grammar is `kira_base::json`'s, the words of a refusal are here.

use kira_base::json::{Invalid, print, scan};
use kira_i18n::messages::catalog::studio;

use super::{Mode, bounded, reason, shown_offset};
use crate::sql::Reason;

/// The app's one "is this JSON": the error is the offset to show, none when nesting is too deep.
pub fn scan_json(text: &str) -> Result<(), Option<usize>> {
    match scan(text) {
        Ok(()) => Ok(()),
        Err(Invalid::At(at)) => Err(Some(shown_offset(text, at))),
        Err(Invalid::TooDeep) => Err(None),
    }
}

pub fn json(text: &str, mode: Mode) -> Result<String, Reason> {
    scan(text).map_err(|failed| match failed {
        Invalid::At(at) => reason(
            studio::BEAUTIFY_INVALID_JSON_ERROR,
            &[("offset", &shown_offset(text, at).to_string())],
        ),
        Invalid::TooDeep => reason(studio::BEAUTIFY_NESTED_TOO_DEEP_ERROR, &[]),
    })?;
    bounded(|out| print(text, mode, out))
}

/// JSON re-indented with values byte for byte, none when it is not JSON.
pub fn indent_json(text: &str) -> Option<String> {
    json(text, Mode::Indented).ok()
}

/// `indent_json`, or the text itself when it is not JSON.
pub fn pretty_json(text: &str) -> String {
    indent_json(text).unwrap_or_else(|| text.to_owned())
}

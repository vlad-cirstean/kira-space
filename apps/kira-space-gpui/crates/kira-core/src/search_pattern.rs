//! A find bar's text and toggles as one pattern, as the web's `compileSearchPattern` makes it.

use regex::{Regex, RegexBuilder};

/// `whole_word` is ignored by a regular expression, which states its own boundaries.
pub fn search_pattern(
    text: &str,
    match_case: bool,
    whole_word: bool,
    regex: bool,
) -> Result<Regex, regex::Error> {
    let pattern = if regex {
        text.to_owned()
    } else if whole_word {
        // ASCII boundaries, as the web's expression has them.
        format!(r"(?-u:\b){}(?-u:\b)", regex::escape(text))
    } else {
        regex::escape(text)
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!match_case)
        .build()
}

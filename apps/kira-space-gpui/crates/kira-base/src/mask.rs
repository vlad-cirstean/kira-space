//! Replaces given secret values in text. It over-masks and never under-masks: a value of one
//! character is masked everywhere.

use std::borrow::Cow;
use std::fmt;

use aho_corasick::{AhoCorasick, MatchKind};

pub const MASK: &str = "••••";

/// The masker of one set of values. `Debug` shows none of them.
#[derive(Clone, Default)]
pub struct Masker(Patterns);

#[derive(Clone, Default)]
enum Patterns {
    #[default]
    None,
    Some(AhoCorasick),
    /// The values could not be built into a matcher, so no text passes.
    Unbuilt,
}

impl Masker {
    /// Masks each value, each non-empty line of a multi-line one, and the JSON-escaped form of
    /// both. Empty values are left out.
    pub fn new<I>(values: I) -> Self
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let mut patterns = Vec::new();
        for value in values {
            let value = value.as_ref();
            add(&mut patterns, value);
            if value.contains(['\r', '\n']) {
                for line in value.split(['\r', '\n']) {
                    add(&mut patterns, line);
                }
            }
        }
        patterns.sort_unstable();
        patterns.dedup();
        if patterns.is_empty() {
            return Self::default();
        }
        // At each place the longest value wins.
        let built = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .build(&patterns);
        Self(built.map_or(Patterns::Unbuilt, Patterns::Some))
    }

    pub fn mask<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match &self.0 {
            Patterns::Some(values) if values.is_match(text) => {
                let mut out = String::with_capacity(text.len());
                values.replace_all_with(text, &mut out, |_, _, out| {
                    out.push_str(MASK);
                    true
                });
                Cow::Owned(out)
            }
            Patterns::Unbuilt if !text.is_empty() => Cow::Borrowed(MASK),
            _ => Cow::Borrowed(text),
        }
    }

    /// No value to mask.
    pub fn is_empty(&self) -> bool {
        matches!(self.0, Patterns::None)
    }
}

impl fmt::Debug for Masker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Masker([hidden])")
    }
}

/// `value`, and how a JSON encoder would write it inside a string: as it is, and with `<`, `>`, `&`
/// and the line separators escaped too, as Go's encoder does.
fn add(patterns: &mut Vec<String>, value: &str) {
    if value.is_empty() {
        return;
    }
    patterns.push(value.to_owned());
    let quoted = serde_json::Value::from(value).to_string();
    let plain = &quoted[1..quoted.len() - 1];
    let html = plain
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    patterns.push(plain.to_owned());
    patterns.push(html);
}

#[cfg(test)]
mod tests {
    use super::Masker;

    #[test]
    fn masks_given_values() {
        let cases: [(&str, &[&str], &str, &str); 7] = [
            ("no values mask nothing", &[], "abc", "abc"),
            ("empty value ignored", &[""], "abc", "abc"),
            (
                "longest first on overlap",
                &["pass", "password1"],
                "x password1 y pass",
                "x •••• y ••••",
            ),
            (
                "multi-line value masks each line",
                &["line1\nline2"],
                "got line2 then line1",
                "got •••• then ••••",
            ),
            (
                "json-escaped form",
                &[r#"a"b\c"#],
                r#"{"k":"a\"b\\c"} a"b\c"#,
                r#"{"k":"••••"} ••••"#,
            ),
            (
                "json-escaped newline",
                &["l1\nl2"],
                r#""l1\nl2""#,
                r#""••••""#,
            ),
            (
                "both escapes of an angle bracket",
                &["a<b"],
                r"a<b a\u003cb",
                "•••• ••••",
            ),
        ];
        for (name, values, input, want) in cases {
            assert_eq!(Masker::new(values).mask(input), want, "{name}");
        }
    }
}

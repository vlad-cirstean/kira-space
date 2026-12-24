//! Preview masking of loaded values, byte for byte as `internal/mask` renders them for agents.
//! A preview only: the security boundary is the Go side.

pub mod review;

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use std::sync::LazyLock;

use hmac::{Hmac, Mac as _};
use regex::Regex;
use sha2::Sha256;
use unicode_segmentation::UnicodeSegmentation as _;

const REDACTED: &str = "[redacted]";
const BULLET: &str = "\u{2022}";
/// Fixed edges, never derived from the column's distribution.
const TEXT_EDGES: [usize; 8] = [1, 8, 16, 32, 64, 128, 256, 512];
/// Excludes I, L, O and U, the alphabet of `internal/mask`.
pub(crate) const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Declared from most to least redacting: the order folds conflicting rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MaskKind {
    Redact,
    Text,
    Date,
    Number,
    Name,
    Email,
}

impl MaskKind {
    /// In the order a picker lists them.
    pub const LISTED: [Self; 6] = [
        Self::Name,
        Self::Email,
        Self::Text,
        Self::Number,
        Self::Date,
        Self::Redact,
    ];

    pub fn label(self) -> Message {
        match self {
            Self::Name => common::FIELD_NAME_LABEL,
            Self::Email => common::FIELD_EMAIL_LABEL,
            Self::Text => common::FIELD_TEXT_LABEL,
            Self::Number => common::FIELD_NUMBER_LABEL,
            Self::Date => common::FIELD_DATE_LABEL,
            Self::Redact => studio::PROJECT_CONNECTION_DIALOG_REDACT_LABEL,
        }
    }

    /// A number is a bucket and a date a poor join key: neither correlates by default.
    pub fn correlates(self) -> bool {
        !matches!(self, Self::Number | Self::Date)
    }

    /// An unknown kind redacts.
    pub fn parse(name: &str) -> Self {
        match name {
            "text" => Self::Text,
            "date" => Self::Date,
            "number" => Self::Number,
            "name" => Self::Name,
            "email" => Self::Email,
            _ => Self::Redact,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Redact => "redact",
            Self::Text => "text",
            Self::Date => "date",
            Self::Number => "number",
            Self::Name => "name",
            Self::Email => "email",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskingRule {
    pub kind: MaskKind,
    pub keep_hint: bool,
    pub correlate: bool,
}

impl MaskingRule {
    /// The rule that redacts at least as much as both on every axis.
    pub fn stricter(self, other: Self) -> Self {
        Self {
            kind: self.kind.min(other.kind),
            keep_hint: self.keep_hint && other.keep_hint,
            correlate: self.correlate && other.correlate,
        }
    }
}

fn bullets(count: usize) -> String {
    BULLET.repeat(count)
}

/// The first grapheme (when hinted) and bullets to the same grapheme length.
fn mask_word(word: &str, keep_hint: bool) -> String {
    let count = word.graphemes(true).count();
    match word.graphemes(true).next() {
        Some(first) if keep_hint && count > 1 => format!("{first}{}", bullets(count - 1)),
        _ => bullets(count),
    }
}

/// `char::is_whitespace` is Go's `unicode.IsSpace` set.
fn mask_name(value: &str, keep_hint: bool) -> String {
    let words: Vec<String> = value
        .split(char::is_whitespace)
        .filter(|w| !w.is_empty())
        .map(|w| mask_word(w, keep_hint))
        .collect();
    if words.is_empty() {
        return REDACTED.to_owned();
    }
    words.join(" ")
}

fn mask_email(value: &str, keep_hint: bool) -> String {
    let Some((local, domain)) = value.rsplit_once('@') else {
        return mask_name(value, keep_hint);
    };
    if local.is_empty() {
        // Would otherwise reassemble as the input when the hint is kept.
        return REDACTED.to_owned();
    }
    let domain = if keep_hint {
        domain.to_owned()
    } else {
        bullets(domain.graphemes(true).count())
    };
    format!("{}@{domain}", mask_word(local, keep_hint))
}

fn bucket(count: usize) -> String {
    if count == 0 {
        return "0".to_owned();
    }
    for pair in TEXT_EDGES.windows(2) {
        if count < pair[1] {
            return format!("{}-{}", pair[0], pair[1]);
        }
    }
    format!("{}+", TEXT_EDGES[TEXT_EDGES.len() - 1])
}

fn mask_text(value: &str) -> String {
    let cap = TEXT_EDGES[TEXT_EDGES.len() - 1];
    let count = value.graphemes(true).take(cap).count();
    format!("{} (text, {} chars)", bullets(3), bucket(count))
}

static NUMERIC: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+\.?[0-9]*|\.[0-9]+)([eE][+-]?[0-9]+)?$").ok());
static PLAIN_DECIMAL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[0-9]+(\.[0-9]+)?$").ok());
static LEADING_DATE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\p{Nd}{4}-\p{Nd}{2}-\p{Nd}{2}").ok());
static DIGIT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\p{Nd}").ok());

fn matches(pattern: &LazyLock<Option<Regex>>, value: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(value))
}

/// Counted on the digits where possible: `log10` of a power of ten can land below the integer.
fn decade(digits: &str, value: f64) -> i32 {
    if matches(&PLAIN_DECIMAL, digits) {
        let (int, fraction) = digits
            .split_once('.')
            .map_or((digits, None), |(i, f)| (i, Some(f)));
        let int = int.trim_start_matches('0');
        if !int.is_empty() {
            return i32::try_from(int.len()).map_or(i32::MAX, |n| n - 1);
        }
        if let Some(fraction) = fraction {
            let zeros = fraction.len() - fraction.trim_start_matches('0').len();
            return i32::try_from(zeros).map_or(i32::MIN, |n| -(n + 1));
        }
    }
    value.log10().floor() as i32
}

fn power_of_ten(k: i32) -> String {
    let zeros = k.unsigned_abs() as usize;
    if k >= 0 {
        format!("1{}", "0".repeat(zeros))
    } else {
        format!("0.{}1", "0".repeat(zeros - 1))
    }
}

/// The sign and a decade, never a digit of the value.
fn mask_number(value: &str) -> String {
    let trimmed = value.trim();
    let number = matches(&NUMERIC, trimmed)
        .then(|| trimmed.parse::<f64>().ok())
        .flatten()
        .filter(|v| v.is_finite());
    let Some(number) = number else {
        return REDACTED.to_owned();
    };
    if number == 0.0 {
        return "0".to_owned();
    }
    let digits = trimmed.trim_start_matches(['+', '-']);
    let k = decade(digits, number.abs());
    let (lower, upper) = (power_of_ten(k), power_of_ten(k + 1));
    if number < 0.0 {
        format!("(-{upper}--{lower}]")
    } else {
        format!("[{lower}-{upper})")
    }
}

/// Keeps the year when hinted, and every separator so the granularity shows.
fn mask_date(value: &str, keep_hint: bool) -> String {
    if !matches(&LEADING_DATE, value) {
        return mask_text(value);
    }
    let split = value
        .char_indices()
        .nth(4)
        .map_or(value.len(), |(at, _)| at);
    let (year, rest) = value.split_at(split);
    let year = if keep_hint {
        year.to_owned()
    } else {
        bullets(4)
    };
    let rest = DIGIT.as_ref().map_or_else(
        || bullets(rest.chars().count()),
        |d| d.replace_all(rest, BULLET).into_owned(),
    );
    year + &rest
}

/// The redaction without a tag.
pub fn visible(rule: MaskingRule, value: &str) -> String {
    match rule.kind {
        MaskKind::Name => mask_name(value, rule.keep_hint),
        MaskKind::Email => mask_email(value, rule.keep_hint),
        MaskKind::Text => mask_text(value),
        MaskKind::Number => mask_number(value),
        MaskKind::Date => mask_date(value, rule.keep_hint),
        MaskKind::Redact => REDACTED.to_owned(),
    }
}

/// `#` and six Crockford characters of `HMAC-SHA256(key, value)`.
pub fn tag(key: &[u8], value: &str) -> Option<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
    mac.update(value.as_bytes());
    let signature = mac.finalize().into_bytes();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    let mut out = String::from("#");
    for byte in signature.iter().take(4) {
        buffer = (buffer << 8 | u32::from(*byte)) & 0xffff;
        bits += 8;
        while bits >= 5 && out.len() < 7 {
            out.push(char::from(CROCKFORD[(buffer >> (bits - 5) & 31) as usize]));
            bits -= 5;
        }
    }
    Some(out)
}

/// The masked form of a value. The empty string stays empty, and numbers carry no tag.
pub fn apply(rule: MaskingRule, key: Option<&[u8]>, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let mut out = visible(rule, value);
    if rule.kind != MaskKind::Number
        && rule.correlate
        && let Some(key) = key.filter(|k| !k.is_empty())
        && let Some(tag) = tag(key, value)
    {
        out.push_str(&tag);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::Value;

    use super::*;

    fn read(dir: &Path, name: &str) -> Value {
        serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap()
    }

    /// The fixtures the Go and TypeScript ports are held to.
    #[test]
    fn matches_the_parity_fixtures() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../kira-space/tests/fixtures/studio/mask");
        let mut cases = 0;
        for entry in fs::read_dir(&dir).unwrap() {
            let file = entry.unwrap().file_name().into_string().unwrap();
            let Some(name) = file.strip_suffix(".input.json") else {
                continue;
            };
            let input = read(&dir, &file);
            let expected = read(&dir, &format!("{name}.expected.json"));
            let rule = MaskingRule {
                kind: MaskKind::parse(input["rule"]["kind"].as_str().unwrap()),
                keep_hint: input["rule"]["keepHint"].as_bool().unwrap(),
                correlate: input["rule"]["correlate"].as_bool().unwrap(),
            };
            let key: Option<Vec<u8>> = input["key"].as_str().map(|hex| {
                (0..hex.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                    .collect()
            });
            let output = input["value"]
                .as_str()
                .map(|value| apply(rule, key.as_deref(), value));
            assert_eq!(output.as_deref(), expected["output"].as_str(), "{name}");
            cases += 1;
        }
        assert!(cases > 60);
    }
}

use std::sync::LazyLock;

use crate::page::TypeClass;
use kira_i18n::format;
use kira_i18n::messages::catalog::studio;
use regex::Regex;

use super::binary::{base64_bytes, is_base64_std, is_base64_url};
use super::{CellFormat, Note};
use crate::beautify::{is_xml, scan_json};

pub struct DetectInput<'a> {
    pub text: &'a str,
    pub type_class: TypeClass,
    /// Used only by the epoch detectors' name hint.
    pub column: &'a str,
}

#[derive(Clone, Debug)]
pub struct Guess {
    pub format: CellFormat,
    /// 0..1. `text` is always present as the 0.10 floor, so the list is never empty.
    pub score: f64,
    pub reason: Note,
}

fn guess(format: CellFormat, score: f64, reason: Note) -> Option<Guess> {
    Some(Guess {
        format,
        score,
        reason,
    })
}

/// Eligibility gates before any detector runs: an int column holding `12345678` is never `hex`.
fn eligible(type_class: TypeClass) -> &'static [CellFormat] {
    use CellFormat::*;
    const ALL: &[CellFormat] = &[
        Text,
        Json,
        Xml,
        Csv,
        Sql,
        Iso8601,
        EpochSeconds,
        EpochMillis,
        Base64,
        Hex,
    ];
    match type_class {
        TypeClass::Json => &[Json, Text],
        TypeClass::Temporal => &[Iso8601, Text],
        TypeClass::Number => &[EpochSeconds, EpochMillis, Text],
        TypeClass::Binary => &[Hex, Base64, Text],
        TypeClass::Boolean => &[Text],
        _ => ALL,
    }
}

/// Equal scores break on this order, highest first.
fn precedence(format: CellFormat) -> usize {
    use CellFormat::*;
    [
        Json,
        Xml,
        Sql,
        Iso8601,
        EpochMillis,
        EpochSeconds,
        Hex,
        Base64,
        Csv,
        Text,
    ]
    .iter()
    .position(|f| *f == format)
    .unwrap_or(0)
}

fn pattern(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Option<Regex>> = LazyLock::new(|| pattern($pattern));
    };
}

fn matches(regex: &LazyLock<Option<Regex>>, value: &str) -> bool {
    regex.as_ref().is_some_and(|r| r.is_match(value))
}

regex!(UUID, "^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$");
regex!(HEX, "^(0x)?([0-9a-fA-F]{2})+$");
regex!(EPOCH_SECONDS, r"^-?[0-9]{9,11}$");
regex!(EPOCH_MILLIS, r"^-?[0-9]{12,14}$");
regex!(TIME_COLUMN, "(?i)(_at|_time|_ts|timestamp|date)$");
// The space separator is required: Postgres renders `timestamptz` with one.
regex!(
    ISO8601,
    r"^[0-9]{4}-[0-9]{2}-[0-9]{2}([T ][0-9]{2}:[0-9]{2}(:[0-9]{2}(\.[0-9]{1,9})?)?(Z|[+-][0-9]{2}(:?[0-9]{2})?)?)?$"
);
regex!(WORD, "[a-zA-Z_][a-zA-Z0-9_]*");

fn trimmed(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r'])
}

fn json(value: &str, type_class: TypeClass) -> Option<Guess> {
    // Gated on the opening character only: a truncated value rarely ends on a bracket.
    let object = value.starts_with('{');
    if !object && !value.starts_with('[') {
        return None;
    }
    match scan_json(value) {
        Ok(()) => guess(
            CellFormat::Json,
            if type_class == TypeClass::Json {
                1.0
            } else {
                0.95
            },
            Note::new(if object {
                studio::CELL_EDITOR_DETECT_VALID_JSON_OBJECT_STATUS
            } else {
                studio::CELL_EDITOR_DETECT_VALID_JSON_ARRAY_STATUS
            }),
        ),
        Err(offset) => guess(
            CellFormat::Json,
            0.35,
            Note::new(studio::CELL_EDITOR_DETECT_INVALID_JSON_STATUS)
                .with("offset", offset.unwrap_or(0).to_string()),
        ),
    }
}

fn xml(value: &str) -> Option<Guess> {
    if !value.starts_with('<') || !value.ends_with('>') {
        return None;
    }
    let lower = value.get(..9).unwrap_or(value).to_ascii_lowercase();
    let declared = lower.starts_with("<?xml") || lower.starts_with("<!doctype");
    if !is_xml(value) {
        return guess(
            CellFormat::Xml,
            0.3,
            Note::new(studio::CELL_EDITOR_DETECT_UNBALANCED_XML_STATUS),
        );
    }
    guess(
        CellFormat::Xml,
        if declared { 0.95 } else { 0.9 },
        Note::new(if declared {
            studio::CELL_EDITOR_DETECT_XML_DECLARATION_STATUS
        } else {
            studio::CELL_EDITOR_DETECT_BALANCED_XML_STATUS
        }),
    )
}

const SQL_LEADING: [&str; 16] = [
    "select", "insert", "update", "delete", "with", "create", "alter", "drop", "truncate",
    "explain", "begin", "commit", "rollback", "grant", "revoke", "merge",
];
const SQL_SECONDARY: [&str; 14] = [
    "from",
    "where",
    "join",
    "values",
    "set",
    "into",
    "group",
    "order",
    "limit",
    "returning",
    "union",
    "having",
    "on",
    "as",
];

fn sql(value: &str) -> Option<Guess> {
    let words = WORD.as_ref()?;
    let mut found = words.find_iter(value);
    let first = found.next()?;
    if first.start() != 0 || !SQL_LEADING.contains(&first.as_str().to_ascii_lowercase().as_str()) {
        return None;
    }
    let clauses = found.any(|w| SQL_SECONDARY.contains(&w.as_str().to_ascii_lowercase().as_str()));
    if clauses {
        guess(
            CellFormat::Sql,
            0.7,
            Note::new(studio::CELL_EDITOR_DETECT_SQL_CLAUSES_STATUS),
        )
    } else {
        guess(
            CellFormat::Sql,
            0.45,
            Note::new(studio::CELL_EDITOR_DETECT_SQL_KEYWORD_STATUS),
        )
    }
}

fn hex(value: &str, type_class: TypeClass) -> Option<Guess> {
    if !matches(&HEX, value) {
        return None;
    }
    let prefixed = value.starts_with("0x");
    let digits = value.strip_prefix("0x").unwrap_or(value);
    let binary = type_class == TypeClass::Binary;
    if digits.len() < 16
        || (!prefixed && !binary && !digits.bytes().any(|b| b.is_ascii_alphabetic()))
    {
        return None;
    }
    guess(
        CellFormat::Hex,
        if prefixed || binary { 1.0 } else { 0.6 },
        Note::new(studio::CELL_EDITOR_DETECT_HEX_STATUS),
    )
}

/// 20 is the floor: a shorter word matches the alphabet too often.
const BASE64_MIN: usize = 20;

fn base64(value: &str) -> Option<Guess> {
    if !is_base64_std(value) && !is_base64_url(value) {
        return None;
    }
    if !value.len().is_multiple_of(4) || value.len() < BASE64_MIN {
        return None;
    }
    // Purely hex-shaped text belongs to hex, and a dashed UUID stays text.
    if value.bytes().all(|b| b.is_ascii_hexdigit()) || matches(&UUID, value) {
        return None;
    }
    let special = value.bytes().any(|b| b"+/=_-".contains(&b));
    let mixed = value.bytes().any(|b| b.is_ascii_uppercase())
        && value.bytes().any(|b| b.is_ascii_lowercase())
        && value.bytes().any(|b| b.is_ascii_digit());
    if !special && !mixed {
        return None;
    }
    base64_bytes(value)?;
    let strong = value.ends_with('=') || value.contains('+') || value.contains('/');
    guess(
        CellFormat::Base64,
        if strong { 0.85 } else { 0.75 },
        Note::new(studio::CELL_EDITOR_DETECT_BASE64_STATUS),
    )
}

fn epoch(format: CellFormat, value: &str, column: &str) -> Option<Guess> {
    let (regex, low, high, reason) = match format {
        CellFormat::EpochSeconds => (
            &EPOCH_SECONDS,
            1e8,
            4.1e9,
            studio::CELL_EDITOR_DETECT_EPOCH_SECONDS_STATUS,
        ),
        _ => (
            &EPOCH_MILLIS,
            1e11,
            4.1e12,
            studio::CELL_EDITOR_DETECT_EPOCH_MILLIS_STATUS,
        ),
    };
    if !matches(regex, value) {
        return None;
    }
    let n: f64 = value.parse().ok()?;
    if n < low || n > high {
        return None;
    }
    let bonus = if matches(&TIME_COLUMN, column) {
        0.1
    } else {
        0.0
    };
    guess(format, f64::min(0.8, 0.7 + bonus), Note::new(reason))
}

fn iso8601(value: &str, type_class: TypeClass) -> Option<Guess> {
    if !matches(&ISO8601, value) {
        return None;
    }
    let score = if type_class == TypeClass::Temporal {
        0.95
    } else {
        0.85
    };
    guess(
        CellFormat::Iso8601,
        score,
        Note::new(studio::CELL_EDITOR_DETECT_ISO8601_STATUS),
    )
}

/// Fields of one line: `"` opens a quoted field, `""` is a literal quote. `None` on bad quoting.
fn csv_fields(line: &str, delimiter: char) -> Option<usize> {
    let mut chars = line.chars().peekable();
    let mut fields = 0;
    loop {
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                if chars.next()? == '"' && chars.next_if_eq(&'"').is_none() {
                    break;
                }
            }
            if chars.peek().is_some_and(|c| *c != delimiter) {
                return None;
            }
        } else {
            while chars.peek().is_some_and(|c| *c != delimiter) {
                chars.next();
            }
        }
        fields += 1;
        if chars.next().is_none() {
            return Some(fields);
        }
    }
}

pub(super) fn non_empty_lines(text: &str) -> Vec<&str> {
    text.split('\n').filter(|l| !l.trim().is_empty()).collect()
}

/// The column count every line agrees on, under the first delimiter that gives two or more.
pub(super) fn csv_columns(lines: &[&str]) -> Option<usize> {
    [',', '\t', ';'].into_iter().find_map(|delimiter| {
        let counts: Vec<usize> = lines
            .iter()
            .map(|line| csv_fields(line, delimiter))
            .collect::<Option<_>>()?;
        let first = *counts.first()?;
        (first >= 2 && counts.iter().all(|c| *c == first)).then_some(first)
    })
}

fn csv_note(lines: usize, columns: usize) -> Note {
    Note::new(studio::CELL_EDITOR_DETECT_CSV_SHAPE_STATUS)
        .with("count", lines as i64)
        .with("columns", columns as i64)
}

fn csv(text: &str) -> Option<Guess> {
    let lines = non_empty_lines(text);
    if lines.len() < 2 {
        return None;
    }
    let columns = csv_columns(&lines)?;
    guess(
        CellFormat::Csv,
        if lines.len() >= 3 { 0.75 } else { 0.6 },
        csv_note(lines.len(), columns),
    )
}

/// Sorted by score, then precedence; never empty.
pub fn detect(input: &DetectInput<'_>) -> Vec<Guess> {
    let text = |score, reason| Guess {
        format: CellFormat::Text,
        score,
        reason: Note::new(reason),
    };
    if input.text.is_empty() {
        return vec![text(1.0, studio::CELL_EDITOR_DETECT_EMPTY_STATUS)];
    }
    let value = trimmed(input.text);
    let mut guesses: Vec<Guess> = eligible(input.type_class)
        .iter()
        .filter_map(|format| match format {
            CellFormat::Json => json(value, input.type_class),
            CellFormat::Xml => xml(value),
            CellFormat::Sql => sql(value),
            CellFormat::Base64 => base64(value),
            CellFormat::Hex => hex(value, input.type_class),
            CellFormat::EpochSeconds | CellFormat::EpochMillis => {
                epoch(*format, value, input.column)
            }
            CellFormat::Iso8601 => iso8601(value, input.type_class),
            CellFormat::Csv => csv(input.text),
            CellFormat::Text => Some(text(0.1, studio::CELL_EDITOR_DETECT_NO_SHAPE_STATUS)),
        })
        .collect();
    guesses.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| precedence(a.format).cmp(&precedence(b.format)))
    });
    guesses
}

/// The one-line reading, `None` when the format implies no decoding.
pub fn describe_value(format: CellFormat, text: &str) -> Option<Note> {
    let value = text.trim();
    let sized = |message, bytes: usize| {
        (bytes > 0).then(|| Note::new(message).with("size", format::bytes(bytes as f64)))
    };
    match format {
        CellFormat::Base64 => sized(
            studio::CELL_EDITOR_DETECT_BASE64_BYTES_STATUS,
            base64_bytes(value)?.len(),
        ),
        CellFormat::Hex => sized(
            studio::CELL_EDITOR_DETECT_HEX_BYTES_STATUS,
            value.strip_prefix("0x").unwrap_or(value).len() / 2,
        ),
        CellFormat::Csv => {
            let lines = non_empty_lines(text);
            Some(csv_note(lines.len(), csv_columns(&lines)?))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(text: &str, type_class: TypeClass, column: &str) -> CellFormat {
        detect(&DetectInput {
            text,
            type_class,
            column,
        })[0]
            .format
    }

    #[test]
    fn eligibility_and_shape_pick_one_format() {
        use CellFormat::*;
        let text = TypeClass::Text;
        assert_eq!(best("12345678", TypeClass::Number, "id"), Text);
        assert_eq!(
            best("1700000000", TypeClass::Number, "created_at"),
            EpochSeconds
        );
        assert_eq!(best("{\"a\":", text, "v"), Json);
        assert_eq!(best("<a><b/></a>", text, "v"), Xml);
        assert_eq!(best("select 1 from t", text, "v"), Sql);
        assert_eq!(best("SGVsbG8sIFdvcmxkIQ==", text, "v"), Base64);
        assert_eq!(best("0xdeadbeefdeadbeef", text, "v"), Hex);
        assert_eq!(
            best("550e8400-e29b-41d4-a716-446655440000", text, "v"),
            Text
        );
        assert_eq!(best("a,b\n\"c,d\",e", text, "v"), Csv);
        assert_eq!(best("2024-01-15 10:23:45.123456+00", text, "v"), Iso8601);
    }
}

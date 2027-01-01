//! A YAML value as the Go app holds it: what it compares (`json.Marshal`), what a rule name reads
//! (`fmt.Sprint`) and what is written back (the source's own text).

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use kira_base::json::{float_text, go_text};
use kira_config::{Doc, Kind, Node, read_yaml};
use regex::{Captures, Regex};
use serde::ser::{Serialize, SerializeMap as _, SerializeSeq as _, Serializer};
use serde_json::{Number, Value};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Null,
    Bool(bool),
    /// Canonical digits.
    Int(String),
    Float(f64),
    Str(String),
    /// The text as written.
    Date(String),
    /// The text as written; JSON cannot hold it.
    NotFinite(String),
    Seq(Vec<Val>),
    Map(BTreeMap<String, Val>),
}

/// Go's error text for a file that is no YAML it can decode.
fn syntax(line: usize, detail: &str) -> String {
    format!("yaml: line {line}: {detail}")
}

const DUPLICATE_KEYS: &str = "yaml: unmarshal errors:";

/// Whether a mapping anywhere holds one key twice, which Go refuses.
fn has_duplicate_key(node: &Node) -> bool {
    match node.kind() {
        Kind::Mapping => {
            let mut seen = HashSet::new();
            node.entries().any(|(key, value)| {
                (key.kind() == Kind::Scalar && !seen.insert((key.tag(), key.value())))
                    || has_duplicate_key(value)
            })
        }
        Kind::Sequence => node.children().iter().any(has_duplicate_key),
        Kind::Scalar | Kind::Alias => false,
    }
}

/// Whether the text reads as YAML at all.
pub(crate) fn probe(text: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(text).map_err(|_| "yaml: invalid UTF-8".to_owned())?;
    let doc = Doc::parse(text).map_err(|e| syntax(e.line, &e.detail))?;
    match doc.root() {
        Some(root) if has_duplicate_key(root) => Err(DUPLICATE_KEYS.to_owned()),
        _ => Ok(()),
    }
}

fn convert(node: &Node, json: &Value) -> Val {
    match (node.kind(), json) {
        (Kind::Mapping, Value::Object(map)) => Val::Map(
            node.entries()
                .filter_map(|(key, value)| {
                    let below = map.get(key.value())?;
                    Some((key.value().to_owned(), convert(value, below)))
                })
                .collect(),
        ),
        (Kind::Sequence, Value::Array(items)) => Val::Seq(
            node.children()
                .iter()
                .zip(items)
                .map(|(node, json)| convert(node, json))
                .collect(),
        ),
        _ => scalar(node, json),
    }
}

fn scalar(node: &Node, json: &Value) -> Val {
    let text = || node.value().to_owned();
    match (node.tag(), json) {
        ("!!null", _) => Val::Null,
        ("!!bool", Value::Bool(flag)) => Val::Bool(*flag),
        ("!!int", Value::Number(number)) => Val::Int(number.to_string()),
        ("!!float", Value::Number(number)) => {
            number.as_f64().map_or_else(|| Val::Str(text()), Val::Float)
        }
        ("!!float", _) => Val::NotFinite(text()),
        ("!!timestamp", _) => Val::Date(text()),
        _ => Val::Str(text()),
    }
}

/// The document's value; `None` for a text with no content. The error is what a user reads.
pub(crate) fn parse(text: &[u8]) -> Result<Option<Val>, String> {
    probe(text)?;
    let file = read_yaml(text).map_err(|problem| problem.message)?;
    let source = std::str::from_utf8(text).map_err(|_| "yaml: invalid UTF-8".to_owned())?;
    let doc = Doc::parse(source).map_err(|e| syntax(e.line, &e.detail))?;
    Ok(doc.root().map(|root| convert(root, &file.value)))
}

/// A timestamp's parts: date, time with any fraction, and the zone as minutes from UTC.
struct Stamp {
    date: (u32, u32, u32),
    time: (u32, u32, u32),
    fraction: String,
    offset: i32,
}

fn numbers(text: &str, separator: char) -> Option<(u32, u32, u32)> {
    let mut parts = text.split(separator).map(|part| part.parse().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

fn stamp(source: &str) -> Option<Stamp> {
    let (date, rest) = source.split_once(['T', 't', ' ']).unwrap_or((source, ""));
    let zone_at = rest.find(['Z', '+', '-']);
    let (time, zone) = rest.split_at(zone_at.unwrap_or(rest.len()));
    let (time, fraction) = time.split_once(['.', ',']).unwrap_or((time, ""));
    let offset = match zone.as_bytes().first() {
        None | Some(b'Z') => 0,
        Some(sign) => {
            let (hours, minutes) = zone.get(1..)?.split_once(':')?;
            let total = hours.parse::<i32>().ok()? * 60 + minutes.parse::<i32>().ok()?;
            if *sign == b'-' { -total } else { total }
        }
    };
    let fraction: String = fraction.chars().take(9).collect();
    Some(Stamp {
        date: numbers(date, '-')?,
        time: if time.is_empty() {
            (0, 0, 0)
        } else {
            numbers(time, ':')?
        },
        fraction: fraction.trim_end_matches('0').to_owned(),
        offset,
    })
}

impl Stamp {
    fn clock(&self, between: char) -> String {
        let ((year, month, day), (hour, minute, second)) = (self.date, self.time);
        let fraction = if self.fraction.is_empty() {
            String::new()
        } else {
            format!(".{}", self.fraction)
        };
        format!("{year:04}-{month:02}-{day:02}{between}{hour:02}:{minute:02}:{second:02}{fraction}")
    }

    fn zone(&self) -> (char, i32, i32) {
        let sign = if self.offset < 0 { '-' } else { '+' };
        let minutes = self.offset.abs();
        (sign, minutes / 60, minutes % 60)
    }
}

/// A date goes through the YAML writer as one plain word: a string that reads as a date would be
/// quoted, and then no longer be a date.
const DATE_MARK: &str = "kiradate0";

static MARKED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"kiradate0((?:[0-9a-f]{2})+)").ok());

fn mark_date(source: &str) -> String {
    let hex: String = source.bytes().map(|b| format!("{b:02x}")).collect();
    format!("{DATE_MARK}{hex}")
}

/// Puts each marked date of a written text back as its source wrote it.
pub(crate) fn plain_dates(text: &str) -> String {
    let Some(marked) = MARKED.as_ref() else {
        return text.to_owned();
    };
    marked
        .replace_all(text, |found: &Captures<'_>| {
            let hex = &found[1];
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
                .collect();
            String::from_utf8_lossy(&bytes).into_owned()
        })
        .into_owned()
}

/// As Go's `time.Time` marshals to JSON.
fn rfc3339(source: &str) -> String {
    let Some(stamp) = stamp(source) else {
        return source.to_owned();
    };
    let text = stamp.clock('T');
    if stamp.offset == 0 {
        return format!("{text}Z");
    }
    let (sign, hours, minutes) = stamp.zone();
    format!("{text}{sign}{hours:02}:{minutes:02}")
}

/// As Go's `time.Time` prints. A zone the machine does not name prints its offset twice.
fn go_time(source: &str) -> String {
    let Some(stamp) = stamp(source) else {
        return source.to_owned();
    };
    let (sign, hours, minutes) = stamp.zone();
    let offset = format!("{sign}{hours:02}{minutes:02}");
    let name = if source.ends_with('Z') || !source.contains(['+']) && stamp.offset == 0 {
        "UTC"
    } else {
        &offset
    };
    format!("{} {offset} {name}", stamp.clock(' '))
}

impl Val {
    pub(crate) fn as_map(&self) -> Option<&BTreeMap<String, Val>> {
        match self {
            Val::Map(map) => Some(map),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(text) => Some(text),
            _ => None,
        }
    }

    fn json_with(&self, date: fn(&str) -> String) -> Result<Value, String> {
        Ok(match self {
            Val::Null => Value::Null,
            Val::Bool(flag) => Value::Bool(*flag),
            Val::Int(digits) => serde_json::from_str(digits).map_err(|e| e.to_string())?,
            Val::Float(float) => Number::from_f64(*float).map_or(Value::Null, Value::Number),
            Val::Str(text) => Value::String(text.clone()),
            Val::Date(source) => Value::String(date(source)),
            Val::NotFinite(source) => {
                let what = if source.to_ascii_lowercase().ends_with("nan") {
                    "NaN"
                } else if source.starts_with('-') {
                    "-Inf"
                } else {
                    "+Inf"
                };
                return Err(format!("json: unsupported value: {what}"));
            }
            Val::Seq(items) => Value::Array(
                items
                    .iter()
                    .map(|item| item.json_with(date))
                    .collect::<Result<_, _>>()?,
            ),
            Val::Map(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| Ok((key.clone(), value.json_with(date)?)))
                    .collect::<Result<_, String>>()?,
            ),
        })
    }

    /// The compact text a merge base holds.
    pub(crate) fn canon(&self) -> Result<String, String> {
        Ok(go_text(&self.json_with(rfc3339)?))
    }

    /// The value to write back. A date is marked, so that `plain_dates` can write it unquoted.
    pub(crate) fn source(&self) -> Value {
        self.json_with(mark_date).unwrap_or(Value::Null)
    }

    /// Go's `fmt.Sprint`, for the name of a permission rule.
    pub(crate) fn sprint(&self) -> String {
        match self {
            Val::Null => "<nil>".to_owned(),
            Val::Bool(flag) => flag.to_string(),
            Val::Int(digits) => digits.clone(),
            Val::Float(float) => float_text(*float, -4, 6),
            Val::Str(text) => text.clone(),
            Val::Date(source) => go_time(source),
            Val::NotFinite(source) => match source.to_ascii_lowercase() {
                s if s.ends_with("nan") => "NaN".to_owned(),
                s if s.starts_with('-') => "-Inf".to_owned(),
                _ => "+Inf".to_owned(),
            },
            Val::Seq(items) => {
                let items: Vec<_> = items.iter().map(Val::sprint).collect();
                format!("[{}]", items.join(" "))
            }
            Val::Map(map) => {
                let items: Vec<_> = map
                    .iter()
                    .map(|(key, value)| format!("{key}:{}", value.sprint()))
                    .collect();
                format!("map[{}]", items.join(" "))
            }
        }
    }
}

/// A value whose object keys serialize sorted, or with `name` and `script` first so that a written
/// entry reads like a person's.
pub(crate) struct Ordered<'a> {
    pub(crate) value: &'a Value,
    pub(crate) name_first: bool,
}

impl Serialize for Ordered<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let child = |value| Ordered {
            value,
            name_first: self.name_first,
        };
        match self.value {
            Value::Object(map) => {
                let rank = |key: &str| match key {
                    "name" if self.name_first => 0,
                    "script" if self.name_first => 1,
                    _ => 2,
                };
                let mut entries: Vec<_> = map.iter().collect();
                entries.sort_by(|a, b| rank(a.0).cmp(&rank(b.0)).then_with(|| a.0.cmp(b.0)));
                let mut out = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    out.serialize_entry(key, &child(value))?;
                }
                out.end()
            }
            Value::Array(items) => {
                let mut out = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    out.serialize_element(&child(item))?;
                }
                out.end()
            }
            other => other.serialize(serializer),
        }
    }
}

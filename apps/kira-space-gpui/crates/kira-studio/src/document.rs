//! Document bodies (canonical EJSON, as the Mongo engine reads them): the node tree a document
//! draws, its Mongo shell, relaxed and plain spellings, and the document view's small rules.

#[cfg(test)]
mod tests;
mod text;

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use kira_wire::model::{SortSpec, SortTerm};
use regex::Regex;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

use crate::celleditor::{CellFormat, iso_utc, parse_timestamp};

pub use text::{CopyAll, copy_all, plain_json, relaxed_text, shell_text};

/// The BSON type a value resolved to; `Json` is a plain value with no wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BsonType {
    Json,
    ObjectId,
    Date,
    Int32,
    Int64,
    Double,
    Decimal128,
    Binary,
    Timestamp,
    RegExp,
    Code,
    DbRef,
    MinKey,
    MaxKey,
    Uuid,
}

impl BsonType {
    pub fn name(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::ObjectId => "ObjectId",
            Self::Date => "Date",
            Self::Int32 => "Int32",
            Self::Int64 => "Int64",
            Self::Double => "Double",
            Self::Decimal128 => "Decimal128",
            Self::Binary => "Binary",
            Self::Timestamp => "Timestamp",
            Self::RegExp => "RegExp",
            Self::Code => "Code",
            Self::DbRef => "DBRef",
            Self::MinKey => "MinKey",
            Self::MaxKey => "MaxKey",
            Self::Uuid => "UUID",
        }
    }
}

/// Which syntax colour a scalar takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    String,
    Number,
    Keyword,
    Bson,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Object,
    Array,
    Scalar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub key: String,
    /// Dotted path, empty for the root: the identity of an expanded node across re-parses.
    pub path: String,
    pub kind: Kind,
    /// A scalar's shell text.
    pub text: String,
    pub token: Token,
    pub bson: BsonType,
    pub children: Vec<Node>,
}

struct Scalar {
    text: String,
    token: Token,
    bson: BsonType,
}

impl Scalar {
    fn new(text: impl Into<String>, token: Token, bson: BsonType) -> Self {
        Self {
            text: text.into(),
            token,
            bson,
        }
    }
}

/// The milliseconds of years 0 to 9999; a sentinel outside keeps its wrapper.
const DATE_RANGE: std::ops::RangeInclusive<f64> = -62_167_219_200_000.0..=253_402_300_799_999.0;

fn date_millis(value: &Value) -> Option<i64> {
    let ms = match value {
        Value::Object(map) => only_str(map, "$numberLong")?.trim().parse::<f64>().ok()?,
        Value::String(text) => parse_timestamp(CellFormat::Iso8601, text)?.0 as f64,
        Value::Number(n) => n.as_f64()?,
        _ => return None,
    };
    DATE_RANGE.contains(&ms).then(|| ms.trunc() as i64)
}

/// The value of `key` when it is the only one.
fn only<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    (map.len() == 1).then(|| map.get(key)).flatten()
}

fn only_str<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    only(map, key)?.as_str()
}

fn str_in<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

/// A finite `$numberDouble`; infinity and NaN have no bare spelling.
fn finite(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Regular expression, code, reference and bound keys: shown as their canonical text.
fn verbatim_type(map: &Map<String, Value>) -> Option<BsonType> {
    if let Some(value) = only(map, "$binary") {
        str_in(value, "base64")?;
        let uuid = str_in(value, "subType")?.eq_ignore_ascii_case("04");
        return Some(if uuid {
            BsonType::Uuid
        } else {
            BsonType::Binary
        });
    }
    if let Some(value) = only(map, "$timestamp") {
        value.get("t")?.as_number()?;
        value.get("i")?.as_number()?;
        return Some(BsonType::Timestamp);
    }
    if let Some(value) = only(map, "$regularExpression") {
        str_in(value, "pattern")?;
        return Some(BsonType::RegExp);
    }
    if is_code(map) {
        return Some(BsonType::Code);
    }
    let keys = map
        .keys()
        .all(|k| matches!(k.as_str(), "$ref" | "$id" | "$db"));
    if keys && map.get("$ref").is_some_and(Value::is_string) && map.contains_key("$id") {
        return Some(BsonType::DbRef);
    }
    if only(map, "$minKey").and_then(Value::as_i64) == Some(1) {
        return Some(BsonType::MinKey);
    }
    (only(map, "$maxKey").and_then(Value::as_i64) == Some(1)).then_some(BsonType::MaxKey)
}

fn is_code(map: &Map<String, Value>) -> bool {
    map.get("$code").is_some_and(Value::is_string)
        && map.keys().all(|k| matches!(k.as_str(), "$code" | "$scope"))
}

/// The shell text of a single-purpose EJSON wrapper; `None` for a plain object.
fn wrapper(map: &Map<String, Value>) -> Option<Scalar> {
    let bson = |text: String, bson| Some(Scalar::new(text, Token::Bson, bson));
    if let Some(id) = only_str(map, "$oid") {
        return bson(format!("ObjectId(\"{id}\")"), BsonType::ObjectId);
    }
    if let Some(value) = only(map, "$date") {
        let at = iso_utc(date_millis(value)?);
        return bson(format!("ISODate(\"{at}\")"), BsonType::Date);
    }
    if let Some(n) = only_str(map, "$numberInt") {
        return bson(format!("NumberInt({n})"), BsonType::Int32);
    }
    if let Some(n) = only_str(map, "$numberLong") {
        return bson(format!("NumberLong(\"{n}\")"), BsonType::Int64);
    }
    if let Some(n) = only_str(map, "$numberDecimal") {
        return bson(format!("NumberDecimal(\"{n}\")"), BsonType::Decimal128);
    }
    if let Some(raw) = only_str(map, "$numberDouble") {
        finite(raw)?;
        return Some(Scalar::new(raw, Token::Number, BsonType::Double));
    }
    let kind = verbatim_type(map)?;
    bson(Value::Object(map.clone()).to_string(), kind)
}

/// A number as the web prints one: no `.0` on a whole value.
fn number(n: f64) -> Value {
    // A whole number prints without a fraction, as `JSON.stringify` writes it.
    if n.fract() == 0.0 && n.abs() < i64::MAX as f64 {
        return Value::from(n as i64);
    }
    serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number)
}

fn scalar(value: &Value) -> Scalar {
    let plain = |text: String, token| Scalar::new(text, token, BsonType::Json);
    match value {
        Value::Null => plain("null".to_owned(), Token::Keyword),
        Value::Bool(b) => plain(b.to_string(), Token::Keyword),
        Value::String(_) => plain(value.to_string(), Token::String),
        Value::Number(n) => {
            let shown = match n.as_i64() {
                Some(n) => Value::from(n),
                None => n.as_f64().map_or_else(|| value.clone(), number),
            };
            plain(shown.to_string(), Token::Number)
        }
        Value::Array(_) | Value::Object(_) => plain(value.to_string(), Token::Bson),
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn container(kind: Kind, key: String, path: String, children: Vec<Node>) -> Node {
    Node {
        key,
        path,
        kind,
        text: String::new(),
        token: Token::String,
        bson: BsonType::Json,
        children,
    }
}

fn leaf(found: Scalar, key: String, path: String) -> Node {
    Node {
        key,
        path,
        kind: Kind::Scalar,
        text: found.text,
        token: found.token,
        bson: found.bson,
        children: Vec::new(),
    }
}

fn node(value: &Value, key: String, path: String) -> Node {
    match value {
        Value::Array(items) => {
            let children = items
                .iter()
                .enumerate()
                .map(|(i, item)| node(item, i.to_string(), join(&path, &i.to_string())))
                .collect();
            container(Kind::Array, key, path, children)
        }
        Value::Object(map) => match wrapper(map) {
            Some(found) => leaf(found, key, path),
            None => {
                let children = map
                    .iter()
                    .map(|(k, v)| node(v, k.clone(), join(&path, k)))
                    .collect();
                container(Kind::Object, key, path, children)
            }
        },
        _ => leaf(scalar(value), key, path),
    }
}

/// `None` for a body that is not a JSON object, such as one cut at the page's size limit: the
/// caller shows the raw text.
pub fn parse(body: &str) -> Option<Node> {
    let parsed: Value = serde_json::from_str(body).ok()?;
    parsed
        .is_object()
        .then(|| node(&parsed, String::new(), String::new()))
}

/// The one-line label of a document's `_id`.
pub fn id_label(id: &str) -> (String, BsonType) {
    let Ok(parsed) = serde_json::from_str::<Value>(id) else {
        return (id.to_owned(), BsonType::Json);
    };
    let found = match &parsed {
        Value::Object(map) => match wrapper(map) {
            Some(found) => found,
            None => return (parsed.to_string(), BsonType::Json),
        },
        other => scalar(other),
    };
    (found.text, found.bson)
}

/// One drawn field of an expanded document.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub node: &'a Node,
    pub depth: usize,
    pub expandable: bool,
    pub expanded: bool,
}

fn walk<'a>(
    node: &'a Node,
    depth: usize,
    toggled: &HashSet<String>,
    open: bool,
    out: &mut Vec<Line<'a>>,
) {
    for child in &node.children {
        let expandable = child.kind != Kind::Scalar;
        let expanded = expandable && open != toggled.contains(&child.path);
        out.push(Line {
            node: child,
            depth,
            expandable,
            expanded,
        });
        if expanded {
            walk(child, depth + 1, toggled, open, out);
        }
    }
}

/// The visible fields of `root`. `toggled` holds the paths turned away from the default, which is
/// closed unless `open`.
pub fn lines<'a>(root: &'a Node, toggled: &HashSet<String>, open: bool) -> Vec<Line<'a>> {
    let mut out = Vec::new();
    walk(root, 0, toggled, open, &mut out);
    out
}

/// The text a collapsed row shows and the page search runs over.
pub fn preview_line(body: &str) -> String {
    body.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The top-level keys of a body that is an object, read without building its values.
fn top_keys(body: &str) -> Option<BTreeMap<String, IgnoredAny>> {
    serde_json::from_str(body).ok()
}

/// How many fields [`parse`] gives the root, at a fraction of its cost: a list sizes every row of a
/// page, and builds the trees only of those it draws.
pub fn field_count(body: &str) -> Option<usize> {
    let keys = top_keys(body)?;
    // A lone `$` key may be an extended JSON wrapper, which `parse` reads as a scalar.
    if keys.len() == 1 && keys.keys().any(|k| k.starts_with('$')) {
        return parse(body).map(|root| root.children.len());
    }
    Some(keys.len())
}

/// Top-level field names of the page's documents, `_id` excluded, in natural order.
pub fn field_names<'a>(bodies: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut names = HashSet::new();
    for body in bodies {
        if let Some(keys) = top_keys(body) {
            names.extend(keys.into_keys().filter(|k| k != "_id"));
        }
    }
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_by(|a, b| kira_i18n::collate::natural_cmp(a, b));
    names
}

/// What closing the fields menu applies: `None` to leave the projection, `Some(None)` to clear it.
/// An untouched close changes nothing, since the names come from the projected page; choosing all
/// (`explicit_all`) is the way past that.
pub fn projection_on_close(
    selected: &[String],
    initial: &[String],
    field_count: usize,
    explicit_all: bool,
) -> Option<Option<Vec<String>>> {
    let same = selected.len() == initial.len() && selected.iter().all(|s| initial.contains(s));
    if !explicit_all && same {
        return None;
    }
    let everything = explicit_all && selected.len() == field_count;
    Some((!selected.is_empty() && !everything).then(|| selected.to_vec()))
}

static BARE_KEY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_.$]+$").ok());
static SORT_TERM: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_.$]+))\s*:\s*(-?1|asc|desc)"#).ok()
});

/// The SORT box's text for a structured sort; `parse_sort` reads it back.
pub fn sort_text(sort: Option<&SortSpec>) -> String {
    let Some(sort) = sort.filter(|s| s.kind == "structured" && !s.terms.is_empty()) else {
        return String::new();
    };
    let terms: Vec<String> = sort
        .terms
        .iter()
        .map(|t| {
            let bare = BARE_KEY.as_ref().is_some_and(|r| r.is_match(&t.column));
            let key = if bare {
                t.column.clone()
            } else {
                Value::from(t.column.clone()).to_string()
            };
            let by = if t.direction == "desc" { -1 } else { 1 };
            format!("{key}: {by}")
        })
        .collect();
    format!("{{ {} }}", terms.join(", "))
}

/// Lenient, as a Mongo shell sort: braces optional, keys bare or quoted, `1`/`-1` or `asc`/`desc`.
/// Fragments that are not `key: value` are skipped.
pub fn parse_sort(text: &str) -> Option<SortSpec> {
    let terms: Vec<SortTerm> = SORT_TERM
        .as_ref()?
        .captures_iter(text)
        .filter_map(|found| {
            let column = [1, 2, 3].iter().find_map(|&at| found.get(at))?;
            let value = found.get(4)?.as_str().to_ascii_lowercase();
            let direction = if value == "-1" || value == "desc" {
                "desc"
            } else {
                "asc"
            };
            Some(SortTerm {
                column: column.as_str().to_owned(),
                direction: direction.to_owned(),
            })
        })
        .collect();
    (!terms.is_empty()).then(|| SortSpec {
        kind: "structured".to_owned(),
        terms,
        text: None,
    })
}

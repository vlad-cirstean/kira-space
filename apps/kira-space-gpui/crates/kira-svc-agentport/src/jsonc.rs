//! Edits a JSON file with comments in place: a changed value is replaced, a new one goes after the
//! last one, and every other byte stays. The placement of comments around a new entry matches the
//! Go app's editor.

use jsonc_parser::ast::Value as Node;
use jsonc_parser::common::{Range, Ranged};
use jsonc_parser::{CollectOptions, parse_to_ast};
use kira_base::json::indent;
use kira_config::same_value;
use serde_json::Value;

use crate::read::{parse_options, top_level};

/// Why an edit is refused. No variant carries text of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// Not JSON with comments and trailing commas, or the top level is no object.
    NotJson,
    /// A value on the way is no object, or the one appended to is no list.
    Shape,
    /// The edited text does not hold what was written.
    Mismatch,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotJson => "not a JSON object",
            Self::Shape => "a value on the path has another shape",
            Self::Mismatch => "the edited file does not hold the new values",
        })
    }
}

/// Where a value stands, and for an object or a list what it holds.
struct Place {
    range: Range,
    kind: Kind,
}

enum Kind {
    /// The end of the last member, and whether there is none.
    Object(Option<usize>),
    List(Option<usize>),
    Scalar,
}

struct Written {
    path: Vec<String>,
    appended: bool,
    value: Value,
}

pub struct Edit {
    text: String,
    /// A new file, or one in the layout `indent` gives: the result keeps that layout.
    indented: bool,
    written: Vec<Written>,
}

fn laid_out(text: &str) -> Option<String> {
    indent(text).map(|mut out| {
        out.push('\n');
        out
    })
}

impl Edit {
    /// `base` is the file's text, empty for a new file.
    pub fn new(base: &str) -> Result<Self, JsonError> {
        let fresh = base.trim().is_empty();
        let text = if fresh { "{}" } else { base };
        top_level(text, &[]).map_err(|_| JsonError::NotJson)?;
        Ok(Self {
            text: text.to_owned(),
            indented: fresh || laid_out(base).as_deref() == Some(base),
            written: Vec::new(),
        })
    }

    /// The value at `path` as data; `None` without one.
    pub fn get(&self, path: &[&str]) -> Option<Value> {
        let (first, rest) = path.split_first()?;
        let mut top = top_level(&self.text, &[first]).ok()?;
        let value: Value = serde_json::from_str(&top.found.remove(*first)?).ok()?;
        rest.iter()
            .try_fold(value, |value, key| value.as_object()?.get(*key).cloned())
    }

    /// Sets the value at `path` to the JSON text `value`, unless it already equals it.
    pub fn set(&mut self, path: &[&str], value: &str) -> Result<(), JsonError> {
        let want: Value = serde_json::from_str(value).map_err(|_| JsonError::NotJson)?;
        if !self.get(path).is_some_and(|old| same_value(&old, &want)) {
            self.parents(path)?;
            match self.place(path)? {
                Some(place) => self.replace(place.range, value),
                None => self.add(path, value)?,
            }
        }
        self.note(path, false, want);
        Ok(())
    }

    /// Adds `value` to the list at `path`, creating it, unless an equal entry is there.
    pub fn append(&mut self, path: &[&str], value: &str) -> Result<(), JsonError> {
        let want: Value = serde_json::from_str(value).map_err(|_| JsonError::NotJson)?;
        let listed = self.get(path);
        let known = listed
            .as_ref()
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|entry| same_value(entry, &want)));
        if !known {
            self.parents(path)?;
            if self.place(path)?.is_none() {
                self.add(path, "[]")?;
            }
            let place = self.place(path)?.ok_or(JsonError::Shape)?;
            let Kind::List(last) = place.kind else {
                return Err(JsonError::Shape);
            };
            self.insert(place.range, last, value);
        }
        self.note(path, true, want);
        Ok(())
    }

    /// The edited text, after every written value was read back from it.
    pub fn finish(mut self) -> Result<String, JsonError> {
        if self.indented {
            self.text = laid_out(&self.text).ok_or(JsonError::Mismatch)?;
        }
        for written in &self.written {
            let path: Vec<&str> = written.path.iter().map(String::as_str).collect();
            let found = self.get(&path).ok_or(JsonError::Mismatch)?;
            let holds = if written.appended {
                found
                    .as_array()
                    .is_some_and(|list| list.iter().any(|v| same_value(v, &written.value)))
            } else {
                same_value(&found, &written.value)
            };
            if !holds {
                return Err(JsonError::Mismatch);
            }
        }
        Ok(self.text)
    }

    fn note(&mut self, path: &[&str], appended: bool, value: Value) {
        self.written.push(Written {
            path: path.iter().map(|key| (*key).to_owned()).collect(),
            appended,
            value,
        });
    }

    /// Creates each missing object on the way to `path`.
    fn parents(&mut self, path: &[&str]) -> Result<(), JsonError> {
        for end in 1..path.len() {
            match self.place(&path[..end])? {
                Some(Place {
                    kind: Kind::Object(_),
                    ..
                }) => {}
                Some(_) => return Err(JsonError::Shape),
                None => self.add(&path[..end], "{}")?,
            }
        }
        Ok(())
    }

    /// Adds the member `path` ends in to its parent.
    fn add(&mut self, path: &[&str], value: &str) -> Result<(), JsonError> {
        let (key, parent) = path.split_last().ok_or(JsonError::Shape)?;
        let place = self.place(parent)?.ok_or(JsonError::Shape)?;
        let Kind::Object(last) = place.kind else {
            return Err(JsonError::Shape);
        };
        // A string always serializes.
        let name = serde_json::to_string(key).unwrap_or_default();
        self.insert(place.range, last, &format!("{name}:{value}"));
        Ok(())
    }

    fn replace(&mut self, range: Range, value: &str) {
        self.text.replace_range(range.start..range.end, value);
    }

    /// Puts `entry` after the last one of the container at `range`, which ends at `last`. A comment
    /// on that entry's line stays with it.
    fn insert(&mut self, range: Range, last: Option<usize>, entry: &str) {
        let close = range.end - 1;
        let mut base = last.unwrap_or(range.start + 1);
        let next = base + blank(&self.text.as_bytes()[base..close]);
        let comma = self.text.as_bytes().get(next) == Some(&b',');
        if comma {
            base = next + 1;
        }
        let tail = &self.text[base..close];
        let mut end = owned_by_previous(tail.as_bytes());
        let trailing = &tail[..end];
        let kept = if trailing.trim().is_empty() {
            ""
        } else {
            trailing
        };
        if trailing.ends_with('\n') {
            end -= 1;
        }
        let separator = if last.is_some() && !comma { "," } else { "" };
        let out = format!("{separator}{kept}{entry}{}", &tail[end..]);
        self.text.replace_range(base..close, &out);
    }

    fn place(&self, path: &[&str]) -> Result<Option<Place>, JsonError> {
        let collect = CollectOptions::default();
        let parsed =
            parse_to_ast(&self.text, &collect, &parse_options()).map_err(|_| JsonError::NotJson)?;
        let mut node = parsed.value.as_ref().ok_or(JsonError::NotJson)?;
        for key in path {
            let Node::Object(object) = node else {
                return Ok(None);
            };
            // The last of a repeated key wins, as when the file is decoded.
            let found = object.properties.iter().rev();
            let found = found.into_iter().find(|p| p.name.as_str() == *key);
            let Some(property) = found else {
                return Ok(None);
            };
            node = &property.value;
        }
        let kind = match node {
            Node::Object(object) => Kind::Object(object.properties.last().map(|p| p.range().end)),
            Node::Array(list) => Kind::List(list.elements.last().map(|v| v.range().end)),
            _ => Kind::Scalar,
        };
        Ok(Some(Place {
            range: node.range(),
            kind,
        }))
    }
}

/// `text` without the top-level member `key`; as it is when it has none or does not parse.
pub fn without_key(text: &str, key: &str) -> String {
    let collect = CollectOptions::default();
    let Ok(parsed) = parse_to_ast(text, &collect, &parse_options()) else {
        return text.to_owned();
    };
    let Some(Node::Object(object)) = parsed.value else {
        return text.to_owned();
    };
    let Some(at) = object
        .properties
        .iter()
        .position(|p| p.name.as_str() == key)
    else {
        return text.to_owned();
    };
    let range = object.properties[at].range();
    let bytes = text.as_bytes();
    let previous = at
        .checked_sub(1)
        .map(|at| object.properties[at].range().end);
    let after = range.end + blank(&bytes[range.end..]);
    let (start, end) = if bytes.get(after) == Some(&b',') {
        let start = previous.map_or(object.range.start + 1, |end| end + blank(&bytes[end..]) + 1);
        (start, after + 1)
    } else {
        (previous.unwrap_or(object.range.start + 1), range.end)
    };
    format!("{}{}", &text[..start], &text[end..])
}

/// The length of the leading run of white space.
fn spaces(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
        .count()
}

/// The length of the comment `bytes` starts with, its line end included; 0 for none.
fn comment(bytes: &[u8]) -> usize {
    let after = |mark: &[u8]| {
        let found = bytes.get(2..)?.windows(mark.len()).position(|w| w == mark);
        Some(found.map_or(bytes.len(), |at| at + 2 + mark.len()))
    };
    let length = match bytes.get(..2) {
        Some(b"//") => after(b"\n"),
        Some(b"/*") => after(b"*/"),
        _ => None,
    };
    length.unwrap_or(0)
}

/// The length of the leading run of white space and comments.
fn blank(bytes: &[u8]) -> usize {
    let mut at = 0;
    loop {
        at += spaces(&bytes[at..]);
        let found = comment(&bytes[at..]);
        if found == 0 {
            return at;
        }
        at += found;
    }
}

fn newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&byte| byte == b'\n').count()
}

/// How much of the text between the last entry and the closing bracket belongs to that entry: up to
/// the first blank line, else a comment that ends its line.
fn owned_by_previous(tail: &[u8]) -> usize {
    let mut at = 0;
    let mut line_ended = 0;
    while at < tail.len() {
        let space = spaces(&tail[at..]);
        if line_ended + newlines(&tail[at..at + space]) >= 2 {
            return at;
        }
        at += space;
        let found = comment(&tail[at..]);
        if found == 0 {
            break;
        }
        line_ended = usize::from(tail[at..at + found].ends_with(b"\n"));
        at += found;
    }
    let space = spaces(tail);
    let end = space + comment(&tail[space..]);
    if newlines(&tail[..end]) == 1 && tail[..end].ends_with(b"\n") {
        end
    } else {
        0
    }
}

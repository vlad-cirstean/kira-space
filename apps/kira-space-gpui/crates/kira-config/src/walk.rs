//! A document's nodes as the JSON value they stand for, each field's place kept by pointer.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value as Json;

use crate::pointer::child;
use crate::problem::Message;
use crate::{Doc, Kind, Node, Problem};

/// Maps a JSON pointer to the place of the field in the file.
#[derive(Debug, Default)]
pub struct Locator(HashMap<String, (i64, i64)>);

impl Locator {
    /// The 1-based line and column of `pointer` or of its nearest known parent; 0, 0 when unknown.
    pub fn at(&self, pointer: &str) -> (i64, i64) {
        let mut pointer = pointer;
        loop {
            if let Some(&place) = self.0.get(pointer) {
                return place;
            }
            if pointer.is_empty() {
                return (0, 0);
            }
            pointer = &pointer[..pointer.rfind('/').unwrap_or(0)];
        }
    }

    fn put(&mut self, pointer: &str, node: &Node) {
        self.0.insert(pointer.to_owned(), place(node));
    }
}

fn place(node: &Node) -> (i64, i64) {
    let number = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
    (number(node.line()), number(node.column()))
}

/// A scalar whose JSON value does not say what the file said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A date or time; the value is the text as written.
    Date,
    /// Infinity or not-a-number, which JSON cannot hold; the value is the text as written.
    NotFinite,
}

/// A file as the JSON value it stands for.
#[derive(Debug)]
pub struct YamlFile {
    /// `Null` for a file with no content.
    pub value: Json,
    pub at: Locator,
    /// The marked scalars by pointer.
    pub marks: BTreeMap<String, Mark>,
}

#[derive(Default)]
struct Walker {
    locator: Locator,
    marks: BTreeMap<String, Mark>,
    problem: Option<Problem>,
}

impl Walker {
    fn fail(&mut self, node: &Node, pointer: &str, message: &Message<'_>) {
        let (line, col) = place(node);
        self.problem.get_or_insert_with(|| Problem {
            line,
            col,
            path: pointer.to_owned(),
            message: message.text(),
        });
    }

    fn value(&mut self, node: &Node, pointer: &str) -> Json {
        if node.anchored() {
            self.fail(node, pointer, &Message::Alias);
        }
        // A container is indexed unless its key already is: errors point at the key.
        if matches!(node.kind(), Kind::Mapping | Kind::Sequence) {
            self.locator
                .0
                .entry(pointer.to_owned())
                .or_insert_with(|| place(node));
        }
        match node.kind() {
            Kind::Alias => {
                self.fail(node, pointer, &Message::Alias);
                Json::Null
            }
            Kind::Mapping => {
                let mut out = serde_json::Map::new();
                for (key, value) in node.entries() {
                    if key.tag() == "!!merge" {
                        self.fail(key, pointer, &Message::Alias);
                        continue;
                    }
                    if key.kind() != Kind::Scalar || key.tag() != "!!str" {
                        self.fail(key, pointer, &Message::Keys);
                        continue;
                    }
                    let below = child(pointer, key.value());
                    self.locator.put(&below, key);
                    let value = self.value(value, &below);
                    out.insert(key.value().to_owned(), value);
                }
                Json::Object(out)
            }
            Kind::Sequence => Json::Array(
                node.children()
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let below = format!("{pointer}/{i}");
                        self.locator.put(&below, item);
                        self.value(item, &below)
                    })
                    .collect(),
            ),
            Kind::Scalar => {
                if let Some(mark) = node.mark() {
                    self.marks.insert(pointer.to_owned(), mark);
                }
                node.scalar_value().into_json()
            }
        }
    }
}

/// The document's value, or the first thing in it that config files do not allow.
pub fn read_yaml(text: &[u8]) -> Result<YamlFile, Problem> {
    let text = std::str::from_utf8(text).map_err(|_| {
        Message::Syntax {
            detail: "the text is not UTF-8",
        }
        .problem()
    })?;
    let doc = Doc::parse(text).map_err(|error| Problem {
        line: i64::try_from(error.line).unwrap_or(i64::MAX),
        message: Message::Syntax {
            detail: &error.detail,
        }
        .text(),
        ..Problem::default()
    })?;
    let mut walker = Walker::default();
    let value = match doc.root() {
        Some(root) => walker.value(root, ""),
        None => Json::Null,
    };
    match walker.problem {
        Some(problem) => Err(problem),
        None => Ok(YamlFile {
            value,
            at: walker.locator,
            marks: walker.marks,
        }),
    }
}

/// `read_yaml` without the marks, for a schema check.
pub(crate) fn walk(text: &[u8]) -> Result<(Json, Locator), Problem> {
    read_yaml(text).map(|file| (file.value, file.at))
}

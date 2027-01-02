//! One thing an import would bring in: its settings edits, its shown text and its state.

use std::collections::BTreeMap;

use kira_config::{RenderOptions, render, same_value};
use kira_wire::agentport::Item;
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::Value;

pub const NEW: &str = "new";
pub const SAME: &str = "same";
pub const CONFLICT: &str = "conflict";
pub const SKIPPED: &str = "skipped";

/// A settings value whose mappings keep the order a reader expects.
#[derive(Clone)]
pub enum Node {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(flag) => serializer.serialize_bool(*flag),
            Self::Int(number) => serializer.serialize_i64(*number),
            Self::Float(number) => serializer.serialize_f64(*number),
            Self::Text(text) => serializer.serialize_str(text),
            Self::List(items) => serializer.collect_seq(items),
            Self::Map(entries) => {
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

impl Node {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// The value as data; key order does not count there.
    pub fn json(&self) -> Value {
        // A node has text keys only, so it always serializes.
        serde_json::to_value(self).unwrap_or_default()
    }

    /// A decoded value with its keys sorted, in every build of `serde_json`.
    fn sorted(value: &Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(flag) => Self::Bool(*flag),
            Value::Number(number) => match (number.as_i64(), number.as_f64()) {
                (Some(whole), _) => Self::Int(whole),
                (None, Some(float)) => Self::Float(float),
                (None, None) => Self::Null,
            },
            Value::String(text) => Self::text(text),
            Value::Array(items) => Self::List(items.iter().map(Self::sorted).collect()),
            Value::Object(map) => {
                let map: BTreeMap<&String, &Value> = map.iter().collect();
                let entries = map.into_iter();
                Self::Map(entries.map(|(k, v)| (k.clone(), Self::sorted(v))).collect())
            }
        }
    }
}

/// One edit of `settings.yaml`: sets a key, or appends to a list unless an equal entry is there.
pub struct Op {
    pub path: Vec<String>,
    pub append: bool,
    pub value: Node,
}

impl Op {
    pub fn set(path: &[&str], value: Node) -> Self {
        Self::new(path, false, value)
    }

    pub fn append(path: &[&str], value: Node) -> Self {
        Self::new(path, true, value)
    }

    fn new(path: &[&str], append: bool, value: Node) -> Self {
        Self {
            path: path.iter().map(|key| (*key).to_owned()).collect(),
            append,
            value,
        }
    }
}

/// A literal credential to seal under `name`. Never printed.
pub struct Pending {
    pub name: String,
    pub value: String,
}

/// An item with what its apply needs. It holds literals, so it is never printed.
pub struct PlanItem {
    pub item: Item,
    pub ops: Vec<Op>,
    pub pending: Vec<Pending>,
    /// An equal entry exists under another name.
    pub same: bool,
    /// The text a context item writes.
    pub context: Option<String>,
}

impl PlanItem {
    pub fn new(id: &str, kind: &str, source: &str) -> Self {
        Self {
            item: Item {
                id: id.to_owned(),
                kind: kind.to_owned(),
                source: source.to_owned(),
                ..Item::default()
            },
            ops: Vec::new(),
            pending: Vec::new(),
            same: false,
            context: None,
        }
    }

    /// The text the ops have in `settings.yaml`.
    pub fn show(&mut self) {
        let texts: Vec<String> = self
            .ops
            .iter()
            .map(|op| snippet(&op.path, &op.value, op.append))
            .collect();
        self.item.text = texts.join("\n");
    }

    /// The state against `current`, the settings as data: the worst of the ops wins.
    pub fn resolve_state(&mut self, current: &Value) {
        if self.item.state == SKIPPED {
            return;
        }
        self.item.state = SAME.to_owned();
        if self.same {
            return;
        }
        for op in &self.ops {
            let existing = lookup(current, &op.path);
            let value = op.value.json();
            let known = match existing {
                Some(Value::Array(list)) if op.append => {
                    list.iter().any(|entry| same_value(entry, &value))
                }
                Some(existing) if !op.append => {
                    if !same_value(existing, &value) {
                        self.item.state = CONFLICT.to_owned();
                        self.item.current = snippet(&op.path, &Node::sorted(existing), false);
                    }
                    true
                }
                _ => false,
            };
            if !known && self.item.state == SAME {
                self.item.state = NEW.to_owned();
            }
        }
    }
}

/// `value` at `path` as the YAML text it has in `settings.yaml`; `append` wraps it in a list.
fn snippet(path: &[String], value: &Node, append: bool) -> String {
    let mut node = if append {
        Node::List(vec![value.clone()])
    } else {
        value.clone()
    };
    for key in path.iter().rev() {
        node = Node::Map(vec![(key.clone(), node)]);
    }
    // A node always serializes, so the text is never lost.
    let text = render(&node, &RenderOptions::default()).unwrap_or_default();
    text.trim_end_matches('\n').to_owned()
}

/// The value at `path` of nested mappings.
pub fn lookup<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter()
        .try_fold(value, |value, key| value.as_object()?.get(key))
}

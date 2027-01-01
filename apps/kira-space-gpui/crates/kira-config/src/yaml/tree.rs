//! The parse of one YAML document into nodes that keep their place in the text.

use std::fmt;
use std::ops::Range;

use granit_parser::{Event, Parser, ScalarStyle, Span, StructureStyle, Tag};

use super::scalar::{self, Resolved};
use super::value::Value;
use crate::walk::Mark;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Scalar,
    Mapping,
    Sequence,
    Alias,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    Quoted,
    /// A literal or folded block scalar.
    BlockScalar,
    Block,
    Flow,
}

/// One node of a document.
#[derive(Clone, Debug)]
pub struct Node {
    kind: Kind,
    style: Style,
    value: String,
    /// The tag written on the node, as `!!str` for the core ones.
    tag: Option<String>,
    anchored: bool,
    line: usize,
    column: usize,
    /// Bytes from the node's first character to its last.
    range: Range<usize>,
    /// A mapping's keys and values in turn.
    children: Vec<Node>,
}

impl Node {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// A scalar's text after escapes.
    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn anchored(&self) -> bool {
        self.anchored
    }

    /// 1-based.
    pub fn line(&self) -> usize {
        self.line
    }

    /// 1-based, in characters.
    pub fn column(&self) -> usize {
        self.column
    }

    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub fn children(&self) -> &[Node] {
        &self.children
    }

    /// A mapping's entries.
    pub fn entries(&self) -> impl Iterator<Item = (&Node, &Node)> {
        let pairs = self.children.as_chunks::<2>().0;
        let mapping = self.kind == Kind::Mapping;
        pairs
            .iter()
            .take(if mapping { usize::MAX } else { 0 })
            .map(|[key, value]| (key, value))
    }

    pub fn tag(&self) -> &str {
        if let Some(tag) = &self.tag {
            return tag;
        }
        match self.kind {
            Kind::Mapping => "!!map",
            Kind::Sequence => "!!seq",
            Kind::Alias => "",
            Kind::Scalar if self.style != Style::Plain => "!!str",
            Kind::Scalar => match scalar::resolve(&self.value) {
                Resolved::Null => "!!null",
                Resolved::Bool(_) => "!!bool",
                Resolved::Int(_) => "!!int",
                Resolved::Float(_) => "!!float",
                Resolved::Timestamp => "!!timestamp",
                Resolved::Merge => "!!merge",
                Resolved::Str => "!!str",
            },
        }
    }

    /// What `scalar_value` does not carry over.
    pub(crate) fn mark(&self) -> Option<Mark> {
        match self.tag() {
            "!!timestamp" => Some(Mark::Date),
            "!!float" => match scalar::resolve(&self.value) {
                Resolved::Float(float) if !float.is_finite() => Some(Mark::NotFinite),
                _ => None,
            },
            _ => None,
        }
    }

    /// A scalar as the JSON value its readers get.
    pub(crate) fn scalar_value(&self) -> Value {
        let found = || scalar::resolve(&self.value);
        match self.tag() {
            "!!null" => return Value::Null,
            "!!bool" => {
                if let Resolved::Bool(flag) = found() {
                    return Value::Bool(flag);
                }
            }
            "!!int" => {
                if let Resolved::Int(digits) = found() {
                    return Value::Number(digits);
                }
            }
            "!!float" => {
                let float = match found() {
                    Resolved::Float(float) => Some(float),
                    Resolved::Int(digits) => digits.parse().ok(),
                    _ => None,
                };
                if let Some(float) = float.filter(|f: &f64| f.is_finite()) {
                    return Value::Number(scalar::format_general(float));
                }
            }
            _ => {}
        }
        Value::String(self.value.clone())
    }

    /// The node as a JSON value; an alias and a key that is not text are left out.
    pub(crate) fn to_value(&self) -> Value {
        match self.kind {
            Kind::Scalar => self.scalar_value(),
            Kind::Alias => Value::Null,
            Kind::Sequence => Value::Seq(self.children.iter().map(Node::to_value).collect()),
            Kind::Mapping => Value::Map(
                self.entries()
                    .map(|(key, value)| (key.value.clone(), value.to_value()))
                    .collect(),
            ),
        }
    }
}

/// Text that is not YAML.
#[derive(Clone, Debug)]
pub struct SyntaxError {
    pub line: usize,
    pub kind: granit_parser::ErrorKind,
    pub detail: String,
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "yaml: line {}: {}", self.line, self.detail)
    }
}

impl std::error::Error for SyntaxError {}

/// The first document of `text`.
pub(crate) struct Tree {
    /// `None` for text with no content.
    pub(crate) root: Option<Node>,
    /// Each comment from its `#` to the end of its line.
    pub(crate) comments: Vec<Range<usize>>,
}

struct Builder<'a> {
    text: &'a str,
    stack: Vec<Node>,
    root: Option<Node>,
    comments: Vec<Range<usize>>,
    /// Where the last token ended, to find a block's indicator after it.
    last_end: usize,
}

pub(crate) fn parse(text: &str) -> Result<Tree, SyntaxError> {
    let mut builder = Builder {
        text,
        stack: Vec::new(),
        root: None,
        comments: Vec::new(),
        last_end: 0,
    };
    for step in Parser::new_from_str(text) {
        let (event, span) = step.map_err(|error| SyntaxError {
            line: error.marker().line(),
            kind: error.kind().clone(),
            detail: error.info(),
        })?;
        if matches!(event, Event::DocumentEnd { .. }) {
            break;
        }
        builder.on(event, span);
    }
    Ok(Tree {
        root: builder.root,
        comments: builder.comments,
    })
}

impl Builder<'_> {
    fn on(&mut self, event: Event<'_>, span: Span) {
        let start = span.start.byte_offset().unwrap_or(0);
        let end = span.end.byte_offset().unwrap_or(start);
        let position = (span.start.line(), span.start.col() + 1);
        match event {
            Event::Comment { .. } => self.comments.push(start..end),
            Event::Scalar {
                value,
                style,
                anchor_id,
                tag,
                ..
            } => {
                let style = match style {
                    ScalarStyle::Plain { .. } => Style::Plain,
                    ScalarStyle::Literal { .. } | ScalarStyle::Folded { .. } => Style::BlockScalar,
                    _ => Style::Quoted,
                };
                let implicit = style == Style::Plain && start == end;
                let mut value = value.into_owned();
                // A block scalar cut off by the end of the file has no final line break.
                if style == Style::BlockScalar
                    && end == self.text.len()
                    && !self.text.ends_with('\n')
                    && value.ends_with('\n')
                {
                    value.pop();
                }
                let mut node = Node {
                    kind: Kind::Scalar,
                    style,
                    // The parser gives an omitted node the text `~`.
                    value: if implicit { String::new() } else { value },
                    tag: tag.map(|t| short_tag(&t)),
                    anchored: anchor_id != 0,
                    line: position.0,
                    column: position.1,
                    range: start..start + self.text[start..end].trim_end().len(),
                    children: Vec::new(),
                };
                if style == Style::BlockScalar {
                    // Its position is the indicator's, not the first content line's.
                    if let Some(at) = self.indicator(&['|', '>'], start) {
                        (node.line, node.column) = self.position(at);
                    }
                }
                self.last_end = node.range.end;
                self.add(node);
            }
            Event::Alias { .. } => {
                self.last_end = end;
                self.add(Node {
                    kind: Kind::Alias,
                    style: Style::Plain,
                    value: String::new(),
                    tag: None,
                    anchored: false,
                    line: position.0,
                    column: position.1,
                    range: start..end,
                    children: Vec::new(),
                });
            }
            Event::MappingStart {
                style,
                anchor_id,
                tag,
                ..
            } => self.open(
                Kind::Mapping,
                style,
                anchor_id,
                tag.as_deref(),
                start,
                position,
            ),
            Event::SequenceStart {
                style,
                anchor_id,
                tag,
                ..
            } => self.open(
                Kind::Sequence,
                style,
                anchor_id,
                tag.as_deref(),
                start,
                position,
            ),
            Event::MappingEnd { .. } | Event::SequenceEnd { .. } => {
                let Some(mut node) = self.stack.pop() else {
                    return;
                };
                if node.style == Style::Flow {
                    node.range.end = end;
                } else if let Some(last) = node.children.last() {
                    node.range.end = last.range.end;
                    // An omitted value or item has no text: the `:` or `-` before it is the end.
                    if last.range.is_empty() {
                        let (after, mark) = match node.children.len().checked_sub(2) {
                            Some(i) if node.kind == Kind::Mapping => {
                                (node.children[i].range.end, ':')
                            }
                            Some(i) => (node.children[i].range.end, '-'),
                            None => (node.range.start, '-'),
                        };
                        if let Some(at) = self.text[after..].find(mark) {
                            node.range.end = node.range.end.max(after + at + 1);
                        }
                    }
                }
                self.last_end = node.range.end;
                self.add(node);
            }
            _ => {}
        }
    }

    fn open(
        &mut self,
        kind: Kind,
        style: StructureStyle,
        anchor_id: usize,
        tag: Option<&Tag>,
        start: usize,
        mut position: (usize, usize),
    ) {
        let style = match style {
            StructureStyle::Flow => Style::Flow,
            _ => Style::Block,
        };
        let mut start = start;
        if kind == Kind::Sequence && style == Style::Block {
            // The parser places a block sequence at its first item, not at that item's `-`.
            if let Some(at) = self.indicator(&['-'], start) {
                start = at;
                position = self.position(at);
            }
        }
        // An anchored or tagged node starts at its property, which may be a line above.
        if (anchor_id != 0 || tag.is_some())
            && let Some(at) = self.indicator(&['&', '!'], start)
        {
            position = self.position(at);
        }
        if style == Style::Flow {
            self.last_end = start + 1;
        }
        self.stack.push(Node {
            kind,
            style,
            value: String::new(),
            tag: tag.map(short_tag),
            anchored: anchor_id != 0,
            line: position.0,
            column: position.1,
            range: start..start,
            children: Vec::new(),
        });
    }

    fn add(&mut self, node: Node) {
        match self.stack.last_mut() {
            Some(parent) => parent.children.push(node),
            None => self.root = Some(node),
        }
    }

    /// The first of `wanted` after the last token and outside comments, at or before `limit`.
    fn indicator(&self, wanted: &[char], limit: usize) -> Option<usize> {
        let mut in_comment = false;
        let mut previous = ' ';
        for (offset, c) in self
            .text
            .get(self.last_end..=limit.min(self.text.len().saturating_sub(1)))
            .or_else(|| self.text.get(self.last_end..))?
            .char_indices()
        {
            if c == '\n' {
                in_comment = false;
            } else if c == '#' && previous.is_whitespace() {
                in_comment = true;
            } else if !in_comment && wanted.contains(&c) {
                return Some(self.last_end + offset);
            }
            previous = c;
        }
        None
    }

    fn position(&self, at: usize) -> (usize, usize) {
        let before = &self.text[..at];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        (
            before.matches('\n').count() + 1,
            before[line_start..].chars().count() + 1,
        )
    }
}

fn short_tag(tag: &Tag) -> String {
    let full = format!("{tag}");
    match full.strip_prefix("tag:yaml.org,2002:") {
        Some(suffix) => format!("!!{suffix}"),
        None => full,
    }
}

//! Edits that cut or insert text at a node's bytes, then parse again.

use std::fmt;
use std::ops::Range;

use kira_wire::configfs::Edit;

use super::render::Emitter;
use super::tree::{Kind, Node, Style, SyntaxError};
use super::value::Value;
use super::{Doc, tree};

#[derive(Debug)]
pub enum EditError {
    EmptyPath,
    /// The path crosses a value that is not a mapping.
    NotMapping,
    /// An append to a value that is not a list.
    NotList,
    Syntax(SyntaxError),
    /// The text would not hold the edited value, so it stays as it was.
    Mismatch,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("configfs: edit: empty path"),
            Self::NotMapping => {
                f.write_str("configfs: the path crosses a value that is not a mapping")
            }
            Self::NotList => f.write_str("configfs: the path holds a value that is not a list"),
            Self::Syntax(error) => write!(f, "configfs: parse: {error}"),
            Self::Mismatch => f.write_str("configfs: this file's layout cannot take that edit"),
        }
    }
}

impl std::error::Error for EditError {}

/// Applies `edits` to `text` in order. Comments and layout outside them stay.
pub fn edit_yaml(text: &str, edits: &[Edit]) -> Result<String, EditError> {
    let start = if text.trim().is_empty() { "{}\n" } else { text };
    let mut doc = Doc::parse(start).map_err(EditError::Syntax)?;
    if doc.root().is_some_and(|root| root.kind() != Kind::Mapping) {
        return Err(EditError::NotMapping);
    }
    for edit in edits {
        if edit.unset {
            doc.unset(&edit.path)?;
        } else {
            doc.set(&edit.path, &edit.value)?;
        }
    }
    Ok(doc.into_text())
}

pub(super) enum Step {
    Set(Value),
    Unset,
    Append(Value),
}

/// One cut and insert.
struct Splice {
    at: Range<usize>,
    with: String,
}

impl Doc {
    pub(super) fn apply(&mut self, path: &[String], step: Step) -> Result<(), EditError> {
        if path.is_empty() {
            return Err(EditError::EmptyPath);
        }
        if self.root().is_some_and(|root| root.kind() != Kind::Mapping) {
            return Err(EditError::NotMapping);
        }
        let before = self
            .root()
            .map_or_else(|| Value::Map(Vec::new()), Node::to_value);
        let expected = expect(&before, path, &step)?;
        let Some(expected) = expected else {
            return Ok(());
        };
        let splice = Writer::new(&self.text, &self.tree).splice(path, &step)?;
        // An emptied mapping may stay as `{}` for its comments.
        let parents = &path[..path.len() - 1];
        let expected = match step {
            Step::Unset => pruned(expected, parents),
            _ => expected,
        };
        let holds = |tree: &tree::Tree| {
            let after = tree
                .root
                .as_ref()
                .map_or_else(|| Value::Map(Vec::new()), Node::to_value);
            match step {
                Step::Unset => pruned(after, parents).same(&expected),
                _ => after.same(&expected),
            }
        };
        let (text, tree) = candidates(&self.text, &self.tree, &splice)
            .into_iter()
            .find_map(|text| {
                let tree = tree::parse(&text).ok()?;
                holds(&tree).then_some((text, tree))
            })
            .ok_or(EditError::Mismatch)?;
        self.text = text;
        self.tree = tree;
        Ok(())
    }
}

/// `old` with `splice` in it, then the other ways of writing it that may be needed for the values
/// to hold.
fn candidates(old: &str, tree: &tree::Tree, splice: &Splice) -> Vec<String> {
    let mut plain = old.to_owned();
    plain.replace_range(splice.at.clone(), &splice.with);
    let mut all = vec![plain];
    // A comment below a new block text, indented like its lines, would become part of it.
    let column = old[..splice.at.start]
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.len() - line.trim_start_matches(' ').len());
    let tail = outdented(&old[splice.at.end..], column);
    if tail != old[splice.at.end..] {
        all.push(format!("{}{}{tail}", &old[..splice.at.start], splice.with));
    }
    if old.ends_with('\n') {
        return all;
    }
    // A block text that ends the file gains a break from any line after it, unless marked `-`.
    if let Some(at) = open_indicator(old, tree).filter(|&at| at < splice.at.start) {
        let mut stripped = all[0].clone();
        stripped.insert(at + 1, '-');
        all.push(stripped);
    }
    let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let broken: Vec<String> = all
        .iter()
        .filter(|text| !text.ends_with('\n'))
        .map(|text| format!("{text}{eol}"))
        .collect();
    all.extend(broken);
    all
}

/// `tail` with the comment lines that follow its first line indented at most `column`.
fn outdented(tail: &str, column: usize) -> String {
    let mut out = String::with_capacity(tail.len());
    let mut comments = true;
    for (i, line) in tail.split_inclusive('\n').enumerate() {
        let body = line.trim_start_matches(' ');
        comments &= i == 0 || body.starts_with('#') || body.trim().is_empty();
        if i > 0 && comments && body.starts_with('#') && line.len() - body.len() > column {
            out.extend(std::iter::repeat_n(' ', column));
            out.push_str(body);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Where the `|` or `>` of a block text ending `old` is, when it has no chomping mark.
fn open_indicator(old: &str, tree: &tree::Tree) -> Option<usize> {
    let mut last = tree.root.as_ref()?;
    while let Some(child) = last.children().last() {
        last = child;
    }
    if last.style() != Style::BlockScalar {
        return None;
    }
    let mut header = old[..last.range().start].trim_end();
    if let Some(comment) = tree.comments.iter().rfind(|c| c.start < header.len()) {
        if comment.end >= header.len() {
            header = old[..comment.start].trim_end();
        }
    }
    let marked = header.trim_end_matches(|c: char| c.is_ascii_digit());
    marked.ends_with(['|', '>']).then(|| marked.len() - 1)
}

/// The value the text must hold after `step`; `None` when there is nothing to change.
fn expect(value: &Value, path: &[String], step: &Step) -> Result<Option<Value>, EditError> {
    let Some((key, rest)) = path.split_first() else {
        return Ok(None);
    };
    let Value::Map(entries) = value else {
        return match step {
            Step::Unset => Ok(None),
            _ => Err(EditError::NotMapping),
        };
    };
    let mut entries = entries.clone();
    let at = entries.iter().position(|(k, _)| k == key);
    if rest.is_empty() {
        match (step, at) {
            (Step::Set(new), Some(i)) if entries[i].1 == *new => return Ok(None),
            (Step::Set(new), Some(i)) => entries[i].1 = new.clone(),
            (Step::Set(new), None) => entries.push((key.clone(), new.clone())),
            (Step::Unset, Some(i)) => {
                entries.remove(i);
            }
            (Step::Unset, None) => return Ok(None),
            (Step::Append(new), Some(i)) => match &mut entries[i].1 {
                Value::Seq(items) => items.push(new.clone()),
                Value::Null => entries[i].1 = Value::Seq(vec![new.clone()]),
                _ => return Err(EditError::NotList),
            },
            (Step::Append(new), None) => {
                entries.push((key.clone(), Value::Seq(vec![new.clone()])));
            }
        }
    } else if let Some(i) = at {
        match expect(&entries[i].1, rest, step)? {
            Some(child) => entries[i].1 = child,
            None => return Ok(None),
        }
    } else {
        match step {
            Step::Unset => return Ok(None),
            _ => {
                if let Some(child) = expect(&Value::Map(Vec::new()), rest, step)? {
                    entries.push((key.clone(), child));
                }
            }
        }
    }
    Ok(Some(Value::Map(entries)))
}

/// `value` without the mappings along `path` that hold nothing.
fn pruned(value: Value, path: &[String]) -> Value {
    let (Some((key, rest)), Value::Map(entries)) = (path.split_first(), &value) else {
        return value;
    };
    Value::Map(
        entries
            .iter()
            .filter_map(|(k, v)| {
                if k != key {
                    return Some((k.clone(), v.clone()));
                }
                let child = pruned(v.clone(), rest);
                let empty = matches!(&child, Value::Map(e) if e.is_empty());
                (!empty).then(|| (k.clone(), child))
            })
            .collect(),
    )
}

/// A mapping on the way to the edited key, with the entry that led into it.
struct Level<'a> {
    mapping: &'a Node,
    entry: Option<(&'a Node, &'a Node)>,
}

struct Writer<'a> {
    text: &'a str,
    root: Option<&'a Node>,
    comments: &'a [Range<usize>],
    step: usize,
}

impl<'a> Writer<'a> {
    fn new(text: &'a str, tree: &'a super::tree::Tree) -> Self {
        let root = tree.root.as_ref();
        Self {
            text,
            root,
            comments: &tree.comments,
            step: root.and_then(indent_step).unwrap_or(2),
        }
    }

    fn splice(&self, path: &[String], step: &Step) -> Result<Splice, EditError> {
        let Some(root) = self.root else {
            // Only comments: the first key goes below them.
            let value = nested(&path[1..], step);
            return Ok(self.at_end(&self.entry_lines(&path[0], &value, 0)));
        };
        let mut levels = vec![Level {
            mapping: root,
            entry: None,
        }];
        for (i, key) in path.iter().enumerate() {
            let mapping = levels[levels.len() - 1].mapping;
            let rest = &path[i + 1..];
            let Some(entry) = mapping.entries().find(|(k, _)| k.value() == key) else {
                if matches!(step, Step::Unset) {
                    break;
                }
                return Ok(self.add_entry(mapping, key, &nested(rest, step)));
            };
            if rest.is_empty() {
                return match step {
                    Step::Set(new) => Ok(self.replace(mapping, entry, new)),
                    Step::Unset => Ok(self.remove(&levels, entry)),
                    Step::Append(new) => self.append(mapping, entry, new),
                };
            }
            let child = entry.1;
            if child.kind() != Kind::Mapping {
                return Err(EditError::NotMapping);
            }
            // A flow mapping `{}` in a block one grows block keys.
            if !matches!(step, Step::Unset)
                && child.style() == Style::Flow
                && mapping.style() == Style::Block
            {
                let grown = expect(&child.to_value(), rest, step)?.unwrap_or(child.to_value());
                return Ok(self.replace(mapping, entry, &grown));
            }
            levels.push(Level {
                mapping: child,
                entry: Some(entry),
            });
        }
        Err(EditError::Mismatch)
    }

    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |i| i + 1)
    }

    /// Where `at`'s line ends, before its line break.
    fn line_end(&self, at: usize) -> usize {
        let end = self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |i| at + i);
        end - usize::from(self.text[at..end].ends_with('\r'))
    }

    fn next_line(&self, at: usize) -> usize {
        self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |i| at + i + 1)
    }

    fn column(&self, at: usize) -> usize {
        // A byte order mark takes no column.
        let line = &self.text[self.line_start(at)..at];
        line.trim_start_matches('\u{feff}').chars().count()
    }

    /// `at`, or its line's end when only blanks lie between.
    fn past_blanks(&self, at: usize) -> usize {
        let end = self.line_end(at).max(at);
        let blank = self.text[at..end]
            .bytes()
            .all(|b| matches!(b, b' ' | b'\t'));
        if blank { end } else { at }
    }

    fn comment_in(&self, range: Range<usize>) -> Option<Range<usize>> {
        self.comments
            .iter()
            .find(|c| range.contains(&c.start))
            .cloned()
    }

    /// Where the comment lines directly above the line at `start`, indented like it, begin.
    fn head_start(&self, start: usize, indent: usize) -> usize {
        let mut head = start;
        while head > 0 {
            let previous = self.line_start(head - 1);
            let line = &self.text[previous..head];
            let trimmed = line.trim_start_matches(' ');
            if !trimmed.starts_with('#') || line.len() - trimmed.len() != indent {
                break;
            }
            head = previous;
        }
        head
    }

    fn with_breaks(&self, text: String) -> String {
        if self.text.contains("\r\n") {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    }

    /// `block` (ending in a line break) as new lines at the end of the file.
    fn at_end(&self, block: &str) -> Splice {
        let len = self.text.len();
        self.lines_at(len, block)
    }

    fn lines_at(&self, at: usize, block: &str) -> Splice {
        let mut with = self.with_breaks(block.to_owned());
        if at == self.text.len() && !self.text.is_empty() && !self.text.ends_with('\n') {
            // The file had no final line break and keeps none.
            with = self.with_breaks(format!("\n{}", block.strip_suffix('\n').unwrap_or(block)));
        }
        Splice { at: at..at, with }
    }

    fn emitter(&self, column: usize) -> (Emitter, usize) {
        let prefix = " ".repeat(column);
        (Emitter::new(prefix, self.step), column)
    }

    fn entry_lines(&self, key: &str, value: &Value, column: usize) -> String {
        let (mut emitter, _) = self.emitter(column);
        emitter.key(key, true);
        emitter.out.push(':');
        emitter.after_colon(value, column);
        finish(emitter.out)
    }

    /// What follows the colon of a key at `column`, starting with a space or a line break.
    fn tail(&self, value: &Value, column: usize, indentless: bool) -> String {
        let (mut emitter, _) = self.emitter(column);
        emitter.out.push(':');
        emitter.indentless = indentless;
        emitter.after_colon(value, column);
        let tail = emitter.out.split_off(column + 1);
        tail.trim_end_matches('\n').to_owned()
            + if tail.ends_with("\n\n") {
                // A kept block scalar owns its last breaks.
                &tail[tail.trim_end_matches('\n').len() + 1..]
            } else {
                ""
            }
    }

    fn flow_text(&self, value: &Value) -> String {
        let mut emitter = Emitter::new(String::new(), self.step);
        emitter.flow(value);
        emitter.out
    }

    fn flow_entry(&self, key: &str, value: &Value) -> String {
        let mut emitter = Emitter::new(String::new(), self.step);
        emitter.flow_entry(key, value);
        emitter.out
    }

    fn add_entry(&self, mapping: &Node, key: &str, value: &Value) -> Splice {
        if mapping.style() == Style::Flow {
            let entry = self.flow_entry(key, value);
            return self.add_flow(mapping, entry);
        }
        let column = self.column(mapping.range().start);
        let mut at = self.next_line(mapping.range().end);
        // Comments indented under the last entry stay with it.
        while at < self.text.len() {
            let line = &self.text[at..self.line_end(at)];
            let trimmed = line.trim_start_matches(' ');
            if !trimmed.starts_with('#') || line.len() - trimmed.len() <= column {
                break;
            }
            at = self.next_line(at);
        }
        self.lines_at(at, &self.entry_lines(key, value, column))
    }

    fn add_flow(&self, collection: &Node, item: String) -> Splice {
        match collection.children().last() {
            Some(last) => {
                let at = last.range().end;
                Splice {
                    at: at..at,
                    with: format!(", {item}"),
                }
            }
            None => {
                let at = collection.range().start + 1;
                Splice {
                    at: at..at,
                    with: item,
                }
            }
        }
    }

    fn replace(&self, mapping: &Node, (key, old): (&Node, &Node), new: &Value) -> Splice {
        if mapping.style() == Style::Flow {
            let mut at = old.range();
            let mut with = self.flow_text(new);
            if at.is_empty() {
                // `{a}` and `{a: }` leave the value out.
                let colon = self.text[key.range().end..at.start].contains(':');
                with = format!("{}{with}", if colon { " " } else { ": " });
                at = at.start..at.start;
            }
            return Splice { at, with };
        }
        let column = self.column(key.range().start);
        let after = self.after_colon(key);
        let old_end = old.range().end.max(after);
        let below = old.range().start >= self.line_end(after)
            && !old.range().is_empty()
            && old.style() == Style::Block;
        let indentless =
            old.kind() == Kind::Sequence && below && self.column(old.range().start) == column;
        let tail = self.tail(new, column, indentless);
        let block = tail.starts_with('\n') || tail.starts_with(" |");
        let on_key_line = self.comment_in(after..self.line_end(after));
        let comment_text = |c: &Range<usize>| format!(" {}", self.text[c.clone()].trim_end());

        if below && tail.starts_with('\n') && old.kind() != Kind::Scalar {
            // Comments between the key and the first item stay.
            let from = self.line_start(old.range().start);
            let with = tail[1..].to_owned();
            return Splice {
                at: from..self.past_blanks(old_end),
                with: self.with_breaks(with),
            };
        }

        let mut at = after..old_end;
        let mut comment = String::new();
        if below {
            if let Some(found) = &on_key_line {
                comment = comment_text(found);
            }
        } else if let Some(found) = on_key_line.filter(|c| c.start < old_end) {
            // A block scalar's header comment.
            comment = comment_text(&found);
        } else if block
            && old.style() != Style::BlockScalar
            && let Some(found) = self.comment_in(old_end..self.line_end(old_end))
        {
            comment = comment_text(&found);
            at.end = found.end;
        }
        // Blanks left behind a block text would become part of it.
        if tail.contains('\n') {
            at.end = self.past_blanks(at.end);
        }
        let with = match tail.find('\n') {
            _ if comment.is_empty() => tail,
            Some(0) => format!("{comment}{tail}"),
            Some(first) => format!("{}{comment}{}", &tail[..first], &tail[first..]),
            None => format!("{tail}{comment}"),
        };
        Splice {
            at,
            with: self.with_breaks(with),
        }
    }

    /// The byte after the `:` that follows `key`.
    fn after_colon(&self, key: &Node) -> usize {
        let end = key.range().end;
        self.text[end..].find(':').map_or(end, |i| end + i + 1)
    }

    fn remove(&self, levels: &[Level<'_>], entry: (&Node, &Node)) -> Splice {
        let mut depth = levels.len() - 1;
        let mut entry = entry;
        loop {
            let mapping = levels[depth].mapping;
            if mapping.entries().count() > 1 {
                return self.cut(mapping, entry);
            }
            let Some(parent) = levels[depth].entry else {
                return self.cut(mapping, entry);
            };
            let above = levels[depth - 1].mapping;
            let start = self.line_start(parent.0.range().start);
            let commented = self.head_start(start, self.column(parent.0.range().start)) < start
                || self
                    .comment_in(parent.0.range().end..self.line_end(parent.0.range().end))
                    .is_some();
            if commented {
                return self.replace(above, parent, &Value::Map(Vec::new()));
            }
            entry = parent;
            depth -= 1;
        }
    }

    fn cut(&self, mapping: &Node, (key, value): (&Node, &Node)) -> Splice {
        let end = value.range().end.max(key.range().end);
        if mapping.style() == Style::Flow {
            return self.cut_flow(mapping, key.range().start, end);
        }
        let only = mapping.entries().count() == 1;
        let first = mapping
            .entries()
            .next()
            .is_some_and(|(k, _)| k.range().start == key.range().start);
        let mut start = self.line_start(key.range().start);
        if !first {
            start = self.head_start(start, self.column(key.range().start));
        }
        let end = self.next_line(end);
        let mut with = String::new();
        let mut at = start..end;
        let root = self
            .root
            .is_some_and(|r| r.range().start == mapping.range().start);
        if only && root {
            with = self.with_breaks("{}\n".to_owned());
        } else if end == self.text.len() && !self.text.ends_with('\n') {
            at.start = self.text[..start].trim_end_matches(['\r', '\n']).len();
        }
        Splice { at, with }
    }

    fn cut_flow(&self, collection: &Node, start: usize, end: usize) -> Splice {
        let previous = collection
            .children()
            .iter()
            .map(|c| c.range().end)
            .filter(|&e| e <= start)
            .max();
        let at = match previous {
            Some(previous) => previous..end,
            None => {
                let rest = &self.text[end..];
                let skipped = rest.len() - rest.trim_start_matches([' ', ',']).len();
                start..end + skipped
            }
        };
        Splice {
            at,
            with: String::new(),
        }
    }

    fn append(
        &self,
        mapping: &Node,
        entry: (&Node, &Node),
        new: &Value,
    ) -> Result<Splice, EditError> {
        let list = entry.1;
        if list.kind() != Kind::Sequence {
            return Ok(self.replace(mapping, entry, &Value::Seq(vec![new.clone()])));
        }
        if list.style() == Style::Flow {
            let item = self.flow_text(new);
            return Ok(self.add_flow(list, item));
        }
        let column = self.column(list.range().start);
        let (mut emitter, _) = self.emitter(column);
        emitter.block_seq(std::slice::from_ref(new), column, true);
        let at = self.next_line(list.range().end);
        Ok(self.lines_at(at, &finish(emitter.out)))
    }
}

fn finish(mut lines: String) -> String {
    if !lines.ends_with('\n') {
        lines.push('\n');
    }
    lines
}

/// The value a missing key gets: the rest of the path as mappings around the new value.
fn nested(rest: &[String], step: &Step) -> Value {
    let leaf = match step {
        Step::Set(new) => new.clone(),
        Step::Append(new) => Value::Seq(vec![new.clone()]),
        Step::Unset => Value::Null,
    };
    rest.iter()
        .rev()
        .fold(leaf, |value, key| Value::Map(vec![(key.clone(), value)]))
}

/// The indent the file's first nested block mapping or list uses.
fn indent_step(node: &Node) -> Option<usize> {
    for (key, value) in node.entries() {
        if value.style() == Style::Block && value.line() > key.line() {
            if let Some(step) = value.column().checked_sub(key.column())
                && (2..=9).contains(&step)
            {
                return Some(step);
            }
            if let Some(step) = indent_step(value) {
                return Some(step);
            }
        }
    }
    None
}

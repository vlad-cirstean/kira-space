//! One emitter for whole files, new nodes and flow snippets, byte for byte as yaml.v3 writes them.

use super::scalar::{self, Resolved};
use super::value::Value;

/// How [`render`] writes.
#[derive(Clone, Copy, Debug)]
pub struct RenderOptions<'a> {
    /// Comment lines above the body, without the `#`.
    pub header: &'a str,
    /// Spaces per level, 2 or 4.
    pub indent: usize,
    /// Collections as `[a]` and `{a: 1}` instead of blocks.
    pub flow: bool,
}

impl Default for RenderOptions<'_> {
    fn default() -> Self {
        Self {
            header: "",
            indent: 2,
            flow: false,
        }
    }
}

/// Renders `value` as a YAML document. A string a YAML reader would re-type is quoted and a
/// multi-line one is a literal block, so a read-back matches.
pub(crate) fn render(value: &Value, options: &RenderOptions<'_>) -> String {
    let mut out = String::new();
    if !options.header.is_empty() {
        for line in options.header.trim_end_matches('\n').split('\n') {
            out.push_str("# ");
            out.push_str(line);
            out.push('\n');
        }
    }
    let mut emitter = Emitter::new(out, options.indent);
    // Only collections have a flow form; a lone scalar is written as in block style.
    if options.flow && matches!(value, Value::Map(_) | Value::Seq(_)) {
        emitter.flow(value);
    } else {
        match value {
            Value::Map(entries) if !entries.is_empty() => emitter.block_map(entries, 0, false),
            Value::Seq(items) if !items.is_empty() => emitter.block_seq(items, 0, false),
            Value::Map(_) | Value::Seq(_) => emitter.flow(value),
            _ => emitter.scalar(value, Place::Root),
        }
    }
    emitter.end_line();
    emitter.out
}

/// Where a scalar sits, which decides the styles it may take.
#[derive(Clone, Copy)]
enum Place {
    Root,
    /// A value or item of a block collection: the column of its key or `-`, and the column a
    /// block body starts at.
    Block(usize, usize),
    /// A block key, on one line when short enough.
    Key(bool),
    Flow,
}

pub(crate) struct Emitter {
    pub(crate) out: String,
    step: usize,
    /// Sequences under a key start at the key's column.
    pub(crate) indentless: bool,
}

impl Emitter {
    pub(crate) fn new(out: String, step: usize) -> Self {
        let step = if (2..=9).contains(&step) { step } else { 2 };
        Self {
            out,
            step,
            indentless: false,
        }
    }

    fn next_level(&self, indent: usize) -> usize {
        self.step * ((indent + self.step) / self.step)
    }

    fn end_line(&mut self) {
        if !self.out.ends_with(is_break) {
            self.out.push('\n');
        }
    }

    fn line(&mut self, indent: usize) {
        self.end_line();
        self.pad(indent);
    }

    fn pad(&mut self, count: usize) {
        self.out.extend(std::iter::repeat_n(' ', count));
    }

    /// `inline`: the first key continues the current line.
    pub(crate) fn block_map(&mut self, entries: &[(String, Value)], indent: usize, inline: bool) {
        for (i, (key, value)) in entries.iter().enumerate() {
            if i > 0 || !inline {
                if self.out.is_empty() {
                    self.pad(indent);
                } else {
                    self.line(indent);
                }
            }
            if is_simple_key(key) {
                self.key(key, true);
                self.out.push(':');
                self.after_colon(value, indent);
            } else {
                self.out.push_str("? ");
                self.scalar_text(
                    key,
                    true,
                    Place::Key(false),
                    (indent, self.next_level(indent)),
                );
                self.line(indent);
                self.out.push(':');
                let below = self.next_level(indent);
                match value {
                    Value::Map(entries) if !entries.is_empty() => {
                        self.pad(below - indent - 1);
                        self.block_map(entries, below, true);
                    }
                    Value::Seq(items) if !items.is_empty() => {
                        self.pad(below - indent - 1);
                        self.block_seq(items, below, true);
                    }
                    _ => self.after_colon(value, indent),
                }
            }
        }
    }

    pub(crate) fn key(&mut self, key: &str, simple: bool) {
        self.scalar_text(key, true, Place::Key(simple), (0, 0));
    }

    /// What follows `key:` of a block mapping whose keys start at `indent`.
    pub(crate) fn after_colon(&mut self, value: &Value, indent: usize) {
        let below = self.next_level(indent);
        match value {
            Value::Map(entries) if !entries.is_empty() => self.block_map(entries, below, false),
            Value::Seq(items) if !items.is_empty() => {
                let at = if self.indentless { indent } else { below };
                self.block_seq(items, at, false);
            }
            Value::Map(_) | Value::Seq(_) => {
                self.out.push(' ');
                self.flow(value);
            }
            _ => {
                self.out.push(' ');
                self.scalar(value, Place::Block(indent, below));
            }
        }
    }

    pub(crate) fn block_seq(&mut self, items: &[Value], indent: usize, inline: bool) {
        for (i, item) in items.iter().enumerate() {
            if i > 0 || !inline {
                if self.out.is_empty() {
                    self.pad(indent);
                } else {
                    self.line(indent);
                }
            }
            self.out.push('-');
            match item {
                Value::Map(entries) if !entries.is_empty() => {
                    self.out.push(' ');
                    self.block_map(entries, indent + 2, true);
                }
                Value::Seq(items) if !items.is_empty() => {
                    self.out.push(' ');
                    self.block_seq(items, indent + 2, true);
                }
                Value::Map(_) | Value::Seq(_) => {
                    self.out.push(' ');
                    self.flow(item);
                }
                _ => {
                    self.out.push(' ');
                    self.scalar(item, Place::Block(indent, indent + 2));
                }
            }
        }
    }

    pub(crate) fn flow(&mut self, value: &Value) {
        match value {
            Value::Seq(items) => {
                self.out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.flow(item);
                }
                self.out.push(']');
            }
            Value::Map(entries) => {
                self.out.push('{');
                for (i, (key, value)) in entries.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.flow_entry(key, value);
                }
                self.out.push('}');
            }
            _ => self.scalar(value, Place::Flow),
        }
    }

    pub(crate) fn flow_entry(&mut self, key: &str, value: &Value) {
        if !is_simple_key(key) {
            self.out.push_str("? ");
        }
        self.scalar_text(key, true, Place::Flow, (0, 0));
        self.out
            .push_str(if is_simple_key(key) { ": " } else { " : " });
        self.flow(value);
    }

    fn scalar(&mut self, value: &Value, place: Place) {
        let body = match place {
            Place::Block(_, body) => body,
            _ => self.step,
        };
        let parent = match place {
            Place::Block(parent, _) => parent,
            _ => 0,
        };
        match value {
            Value::Null => self.out.push_str("null"),
            Value::Bool(flag) => self.out.push_str(if *flag { "true" } else { "false" }),
            Value::Number(text) => {
                let integer = !text.contains(['.', 'e', 'E']);
                if integer && matches!(scalar::resolve(text), Resolved::Float(_)) {
                    self.out.push_str("!!int ");
                }
                self.out.push_str(text);
            }
            Value::String(text) => self.scalar_text(text, false, place, (parent, body)),
            Value::Seq(_) | Value::Map(_) => self.flow(value),
        }
    }

    /// `columns` are the parent's and the block body's.
    fn scalar_text(&mut self, text: &str, is_key: bool, place: Place, columns: (usize, usize)) {
        let found = Analysis::of(text);
        let flow = matches!(place, Place::Flow);
        let simple_key = matches!(place, Place::Key(true)) || (is_key && flow);
        let multiline = found.multiline;
        let mut style = if text.contains('\n') {
            Style::Literal
        } else if scalar::resolve(text) == Resolved::Str {
            Style::Plain
        } else {
            Style::Double
        };
        // Quoted with escapes: YAML 1.2 readers do not take these for line breaks, so any
        // other style would change the value.
        if simple_key && multiline || text.contains(['\u{85}', '\u{2028}', '\u{2029}']) {
            style = Style::Double;
        }
        if style == Style::Plain {
            let allowed = if flow {
                found.flow_plain
            } else {
                found.block_plain
            };
            if !allowed || (text.is_empty() && (flow || simple_key)) {
                style = Style::Single;
            }
        }
        if style == Style::Single && !found.single {
            style = Style::Double;
        }
        if style == Style::Literal && (!found.block || flow || simple_key) {
            style = Style::Double;
        }
        match style {
            Style::Plain => self.out.push_str(text),
            Style::Single => self.single_quoted(text, columns.1),
            Style::Double => self.double_quoted(text),
            Style::Literal => self.literal(text, columns),
        }
    }

    fn single_quoted(&mut self, text: &str, body: usize) {
        self.out.push('\'');
        let mut after_break = false;
        for c in text.chars() {
            if is_break(c) {
                if !after_break && c == '\n' {
                    self.out.push('\n');
                }
                self.out.push(c);
                after_break = true;
                continue;
            }
            if after_break {
                self.pad(body);
                after_break = false;
            }
            if c == '\'' {
                self.out.push('\'');
            }
            self.out.push(c);
        }
        self.out.push('\'');
    }

    fn double_quoted(&mut self, text: &str) {
        self.out.push('"');
        // yaml.v3 escapes every character of a string that starts with a byte order mark.
        let all = text.starts_with('\u{feff}');
        for c in text.chars() {
            if !all && is_printable(c) && c != '\u{feff}' && !is_break(c) && c != '"' && c != '\\' {
                self.out.push(c);
                continue;
            }
            self.out.push('\\');
            let short = match c {
                '\0' => Some('0'),
                '\u{7}' => Some('a'),
                '\u{8}' => Some('b'),
                '\t' => Some('t'),
                '\n' => Some('n'),
                '\u{b}' => Some('v'),
                '\u{c}' => Some('f'),
                '\r' => Some('r'),
                '\u{1b}' => Some('e'),
                '"' => Some('"'),
                '\\' => Some('\\'),
                '\u{85}' => Some('N'),
                '\u{a0}' => Some('_'),
                '\u{2028}' => Some('L'),
                '\u{2029}' => Some('P'),
                _ => None,
            };
            if let Some(short) = short {
                self.out.push(short);
                continue;
            }
            let code = u32::from(c);
            let escape = match code {
                0..=0xFF => format!("x{code:02X}"),
                0x100..=0xFFFF => format!("u{code:04X}"),
                _ => format!("U{code:08X}"),
            };
            self.out.push_str(&escape);
        }
        self.out.push('"');
    }

    fn literal(&mut self, text: &str, (parent, body): (usize, usize)) {
        self.out.push('|');
        if text.starts_with(|c: char| c == ' ' || is_break(c)) {
            // With content, yaml.v3's hint (the step) can point past it; blank text takes either.
            let hint = if text.chars().all(is_break) {
                self.step
            } else {
                body - parent
            };
            let hint = u8::try_from(hint).unwrap_or(2);
            self.out.push(char::from(b'0' + hint));
        }
        let mut last = text.chars().rev();
        match (last.next(), last.next()) {
            (Some(end), _) if !is_break(end) => self.out.push('-'),
            (Some(_), None) => self.out.push('+'),
            (Some(_), Some(before)) if is_break(before) => self.out.push('+'),
            (None, _) => self.out.push('-'),
            _ => {}
        }
        self.out.push('\n');
        let mut at_line_start = true;
        for c in text.chars() {
            if is_break(c) {
                self.out.push(c);
                at_line_start = true;
                continue;
            }
            if at_line_start {
                self.pad(body);
                at_line_start = false;
            }
            self.out.push(c);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Plain,
    Single,
    Double,
    Literal,
}

fn is_simple_key(key: &str) -> bool {
    key.len() <= 128 && !key.contains(is_break)
}

pub(crate) fn is_break(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// yaml.v3's printable set: no control characters and nothing above the basic plane.
fn is_printable(c: char) -> bool {
    matches!(c, '\n' | ' '..='~' | '\u{a0}'..='\u{fffd}') && c != '\u{feff}'
}

/// Which styles a string may take.
struct Analysis {
    multiline: bool,
    flow_plain: bool,
    block_plain: bool,
    single: bool,
    block: bool,
}

impl Analysis {
    fn of(text: &str) -> Self {
        if text.is_empty() {
            return Self {
                multiline: false,
                flow_plain: false,
                block_plain: true,
                single: true,
                block: false,
            };
        }
        let chars: Vec<char> = text.chars().collect();
        let blankz = |c: char| c == ' ' || c == '\t' || c == '\0' || is_break(c);
        let marker = text.starts_with("---") || text.starts_with("...");
        let (mut block_indicator, mut flow_indicator) = (marker, marker);
        let (mut breaks, mut special, mut tabs) = (false, false, false);
        let (mut break_space, mut space_break) = (false, false);
        let (mut previous_space, mut previous_break) = (false, false);
        let mut preceded_by_blank = true;
        for (i, &c) in chars.iter().enumerate() {
            let followed_by_blank = chars
                .get(i + 1)
                .is_none_or(|&next| next == ' ' || next == '\t');
            match c {
                '#' | ',' | '[' | ']' | '{' | '}' | '&' | '*' | '!' | '|' | '>' | '\'' | '"'
                | '%' | '@' | '`'
                    if i == 0 =>
                {
                    flow_indicator = true;
                    block_indicator = true;
                }
                '?' | ':' if i == 0 => {
                    flow_indicator = true;
                    block_indicator |= followed_by_blank;
                }
                '-' if i == 0 && followed_by_blank => {
                    flow_indicator = true;
                    block_indicator = true;
                }
                ',' | '?' | '[' | ']' | '{' | '}' if i > 0 => flow_indicator = true,
                ':' if i > 0 => {
                    flow_indicator = true;
                    block_indicator |= followed_by_blank;
                }
                '#' if i > 0 && preceded_by_blank => {
                    flow_indicator = true;
                    block_indicator = true;
                }
                _ => {}
            }
            if c == '\t' {
                tabs = true;
            } else if !is_printable(c) {
                special = true;
            }
            if c == ' ' {
                break_space |= previous_break;
                previous_space = true;
                previous_break = false;
            } else if is_break(c) {
                breaks = true;
                space_break |= previous_space;
                previous_space = false;
                previous_break = true;
            } else {
                previous_space = false;
                previous_break = false;
            }
            preceded_by_blank = blankz(c);
        }
        let first = chars[0];
        let last = chars[chars.len() - 1];
        let edge_blank = first == ' ' || is_break(first) || last == ' ' || is_break(last);
        let unsafe_plain = edge_blank || break_space || space_break || tabs || special || breaks;
        Self {
            multiline: breaks,
            flow_plain: !unsafe_plain && !flow_indicator,
            block_plain: !unsafe_plain && !block_indicator,
            single: !(break_space || space_break || tabs || special),
            block: !(last == ' ' || space_break || special),
        }
    }
}

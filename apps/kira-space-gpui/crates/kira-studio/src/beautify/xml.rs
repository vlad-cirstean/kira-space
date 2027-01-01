//! XML and HTML reindented from exact source slices. The tokenizer reads markup as `htmlparser2`
//! does in XML mode, lenient enough for pasted HTML; no XML crate of the workspace accepts that.

use kira_base::json::spaces;
use std::collections::HashMap;

use kira_i18n::message::Message;
use kira_i18n::messages::catalog::studio;

use super::{Mode, bounded, reason, shown_offset};
use crate::sql::Reason;

/// Deeper than any real document.
const MAX_DEPTH: usize = 1000;
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

struct Element<'a> {
    name: &'a str,
    open: &'a str,
    close: Option<&'a str>,
    children: Vec<Node<'a>>,
}

enum Node<'a> {
    Element(Element<'a>),
    Text(&'a str),
    /// A comment, CDATA section, instruction or declaration.
    Raw(&'a str),
}

type Parsed<T = ()> = Result<T, Reason>;

/// Turns the tokenizer's events into the tree, and keeps track of the source taken so far.
struct Tree<'a> {
    text: &'a str,
    done: usize,
    /// Where the current event starts, and the last byte it covers.
    start: usize,
    end: usize,
    ending: bool,
    open_start: usize,
    /// Names of the tags open in the source, void ones included.
    names: Vec<&'a str>,
    /// How many of `names` each name has, so a stray close tag costs no scan.
    open_names: HashMap<&'a str, usize>,
    root: Vec<Node<'a>>,
    stack: Vec<Element<'a>>,
}

impl<'a> Tree<'a> {
    fn fail(&self, message: Message, offset: usize, params: &[(&'static str, &str)]) -> Reason {
        let offset = shown_offset(self.text, offset).to_string();
        let mut all = params.to_vec();
        all.push(("offset", &offset));
        reason(message, &all)
    }

    fn push(&mut self, node: Node<'a>) {
        match self.stack.last_mut() {
            Some(top) => top.children.push(node),
            None => self.root.push(node),
        }
    }

    /// Past the next `close` at or after `from`, or the end of the text.
    fn end_of(&self, close: &str, from: usize) -> usize {
        self.text
            .get(from..)
            .and_then(|rest| rest.find(close))
            .map_or(self.text.len(), |at| from + at + close.len())
    }

    /// Why the parser skipped input at `at`: a stray close tag, or a tag cut off by the end.
    fn skipped(&self, at: usize) -> Reason {
        let rest = self.text.get(at..).unwrap_or_default();
        if !rest.starts_with("</") {
            return self.fail(studio::BEAUTIFY_UNTERMINATED_TAG_ERROR, at, &[]);
        }
        let found = &self.text[at..self.end_of(">", at)];
        if found.ends_with("/>") {
            return self.fail(studio::BEAUTIFY_MALFORMED_CLOSING_TAG_ERROR, at, &[]);
        }
        match self.stack.last() {
            Some(top) => self.mismatched(top.name, found, at),
            None => self.fail(
                studio::BEAUTIFY_UNMATCHED_CLOSE_ERROR,
                at,
                &[("tag", found)],
            ),
        }
    }

    fn mismatched(&self, name: &str, found: &str, at: usize) -> Reason {
        let expected = format!("<{name}>");
        self.fail(
            studio::BEAUTIFY_MISMATCHED_CLOSE_ERROR,
            at,
            &[("expected", &expected), ("found", found)],
        )
    }

    /// Source from `done` to `end`; none when an earlier event already took it.
    fn take(&mut self, end: usize) -> Parsed<Option<&'a str>> {
        if self.start > self.done {
            return Err(self.skipped(self.done));
        }
        // Compared unclamped: a section cut off at the very end yields empty text, then fails.
        if end <= self.done {
            return Ok(None);
        }
        let end = end.min(self.text.len());
        let raw = &self.text[self.done..end];
        self.done = end;
        Ok(Some(raw))
    }

    fn leaf(
        &mut self,
        end: usize,
        terminator: &str,
        message: Message,
        params: &[(&'static str, &str)],
    ) -> Parsed {
        let start = self.done;
        if let Some(raw) = self.take(end)? {
            if !raw.ends_with(terminator) {
                return Err(self.fail(message, start, params));
            }
            self.push(Node::Raw(raw));
        }
        Ok(())
    }

    fn opened(&mut self, name: &'a str) -> Parsed {
        let Some(open) = self.take(self.end + 1)? else {
            return Ok(());
        };
        let element = Element {
            name,
            open,
            close: None,
            children: Vec::new(),
        };
        if open.ends_with("/>") || VOID.contains(&name.to_lowercase().as_str()) {
            self.push(Node::Element(element));
        } else if self.stack.len() >= MAX_DEPTH {
            return Err(reason(studio::BEAUTIFY_NESTED_TOO_DEEP_ERROR, &[]));
        } else {
            self.stack.push(element);
        }
        Ok(())
    }

    fn closed(&mut self, name: &str, implied: bool) -> Parsed {
        // A void or self-closing element was never pushed.
        if self.stack.last().is_none_or(|top| top.name != name) {
            return Ok(());
        }
        if !implied {
            let start = self.done;
            let close = self.take(self.end_of(">", self.done))?;
            if close.is_some_and(|close| close.ends_with("/>")) {
                return Err(self.fail(studio::BEAUTIFY_MALFORMED_CLOSING_TAG_ERROR, start, &[]));
            }
            if let Some(mut element) = self.stack.pop() {
                element.close = close;
                self.push(Node::Element(element));
            }
            return Ok(());
        }
        if self.done < self.text.len() && self.start > self.done {
            return Err(self.skipped(self.done));
        }
        if self.ending {
            let tag = format!("<{name}>");
            return Err(self.fail(
                studio::BEAUTIFY_UNCLOSED_TAG_ERROR,
                self.text.len(),
                &[("tag", &tag)],
            ));
        }
        let found = self
            .text
            .get(self.done..self.end_of(">", self.done))
            .unwrap_or_default();
        Err(self.mismatched(name, found, self.done))
    }

    fn open_name(&mut self, name: &'a str, end: usize) {
        self.end = end;
        self.open_start = self.start;
        self.names.push(name);
        *self.open_names.entry(name).or_default() += 1;
    }

    fn pop_name(&mut self) -> Option<&'a str> {
        let name = self.names.pop()?;
        if let Some(count) = self.open_names.get_mut(name) {
            *count -= 1;
        }
        Some(name)
    }

    /// The `>` of an open tag; a self-closing one is closed at once.
    fn open_end(&mut self, at: usize, self_closing: bool) -> Parsed {
        self.end = at;
        self.start = self.open_start;
        let name = self.names.last().copied().unwrap_or_default();
        self.opened(name)?;
        if self_closing {
            self.pop_name();
            self.closed(name, true)?;
        }
        self.start = at + 1;
        Ok(())
    }

    fn close_name(&mut self, name: &str, end: usize) -> Parsed {
        self.end = end;
        if self.open_names.get(name).is_some_and(|&count| count > 0)
            && let Some(position) = self.names.iter().rposition(|open| *open == name)
        {
            while self.names.len() > position {
                let Some(open) = self.pop_name() else { break };
                self.closed(open, self.names.len() > position)?;
            }
        }
        self.start = end + 1;
        Ok(())
    }

    /// Text up to `end`, exclusive.
    fn chars(&mut self, end: usize) -> Parsed {
        self.end = end.saturating_sub(1);
        let start = self.done;
        if let Some(raw) = self.take(end)? {
            match raw.find('<') {
                None => self.push(Node::Text(raw)),
                // A construct the tokenizer gave up on.
                Some(at) => {
                    let offset = start + at;
                    let rest = &raw[at..];
                    return Err(if rest.starts_with("<?") {
                        self.fail(studio::BEAUTIFY_UNTERMINATED_INSTRUCTION_ERROR, offset, &[])
                    } else if is_doctype(rest) {
                        self.fail(
                            studio::BEAUTIFY_UNTERMINATED_DECLARATION_ERROR,
                            offset,
                            &[("keyword", "DOCTYPE")],
                        )
                    } else {
                        self.fail(studio::BEAUTIFY_MALFORMED_TAG_ERROR, offset, &[])
                    });
                }
            }
        }
        self.start = end;
        Ok(())
    }

    /// A comment or CDATA section ending at `at`.
    fn section(&mut self, at: usize, cdata: bool) -> Parsed {
        self.end = at;
        if cdata {
            self.leaf(
                at + 1,
                "]]>",
                studio::BEAUTIFY_UNTERMINATED_SECTION_ERROR,
                &[("keyword", "CDATA")],
            )?;
        } else {
            self.leaf(
                at + 1,
                "-->",
                studio::BEAUTIFY_UNTERMINATED_COMMENT_ERROR,
                &[],
            )?;
        }
        self.start = at + 1;
        Ok(())
    }

    fn instruction(&mut self, question: usize) -> Parsed {
        self.end = question;
        let end = self.end_of("?>", self.done + 2);
        self.leaf(
            end,
            "?>",
            studio::BEAUTIFY_UNTERMINATED_INSTRUCTION_ERROR,
            &[],
        )?;
        self.start = question + 1;
        Ok(())
    }

    fn declaration(&mut self, at: usize) -> Parsed {
        self.end = at;
        if !is_doctype(self.text.get(self.done..).unwrap_or_default()) {
            return Err(self.fail(studio::BEAUTIFY_MALFORMED_TAG_ERROR, self.done, &[]));
        }
        // The tokenizer ends a declaration at its first `>`; an internal subset runs to `]>`.
        let subset = self
            .text
            .get(self.done..at + 1)
            .and_then(|raw| raw.find(['>', '[']).map(|i| raw.as_bytes()[i] == b'['))
            .unwrap_or(false);
        let terminator = if subset { "]>" } else { ">" };
        let end = if subset {
            self.end_of(terminator, self.done)
        } else {
            at + 1
        };
        self.leaf(
            end,
            terminator,
            studio::BEAUTIFY_UNTERMINATED_DECLARATION_ERROR,
            &[("keyword", "DOCTYPE")],
        )?;
        self.start = at + 1;
        Ok(())
    }

    fn finish(&mut self) -> Parsed {
        self.end = self.start;
        while let Some(name) = self.pop_name() {
            self.closed(name, true)?;
        }
        if self.done < self.text.len() {
            return Err(self.skipped(self.done));
        }
        Ok(())
    }
}

fn is_doctype(text: &str) -> bool {
    text.as_bytes()
        .get(..9)
        .is_some_and(|head| head.eq_ignore_ascii_case(b"<!doctype"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Text,
    BeforeTagName,
    InTagName,
    InSelfClosingTag,
    BeforeClosingTagName,
    InClosingTagName,
    AfterClosingTagName,
    BeforeAttributeName,
    InAttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    InQuotedValue(u8),
    InUnquotedValue,
    BeforeDeclaration,
    InDeclaration,
    InProcessingInstruction,
    BeforeComment,
    CdataSequence,
    InSpecialComment,
    InComment,
    InCdata,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\n' | b'\t' | 0x0c | b'\r')
}

fn ends_tag_section(byte: u8) -> bool {
    byte == b'/' || byte == b'>' || is_space(byte)
}

struct Tokenizer {
    state: State,
    /// Where the section being read starts.
    section: usize,
    /// Progress through the terminator of a comment, CDATA or instruction.
    matched: usize,
}

impl Tokenizer {
    fn text_from(&mut self, at: usize) {
        self.state = State::Text;
        self.section = at;
    }

    /// Reads the byte at `at` and answers where to go on.
    fn step<'a>(&mut self, tree: &mut Tree<'a>, at: usize) -> Parsed<usize> {
        let text: &'a str = tree.text;
        let bytes = text.as_bytes();
        let byte = bytes[at];
        let find = |wanted: u8| {
            bytes[at..]
                .iter()
                .position(|b| *b == wanted)
                .map(|i| at + i)
        };
        match self.state {
            State::Text => {
                let Some(lt) = find(b'<') else {
                    return Ok(bytes.len());
                };
                if lt > self.section {
                    tree.chars(lt)?;
                }
                self.state = State::BeforeTagName;
                self.section = lt;
                return Ok(lt + 1);
            }
            State::BeforeTagName => match byte {
                b'!' => {
                    self.state = State::BeforeDeclaration;
                    self.section = at + 1;
                }
                b'?' => {
                    self.state = State::InProcessingInstruction;
                    self.matched = 0;
                    self.section = at + 1;
                }
                b'/' => self.state = State::BeforeClosingTagName,
                _ if !ends_tag_section(byte) => {
                    self.state = State::InTagName;
                    self.section = at;
                }
                _ => {
                    self.state = State::Text;
                    return Ok(at);
                }
            },
            State::InTagName => {
                if ends_tag_section(byte) {
                    tree.open_name(&text[self.section..at], at);
                    self.state = State::BeforeAttributeName;
                    return Ok(at);
                }
            }
            State::BeforeClosingTagName => {
                if byte == b'>' {
                    self.state = State::Text;
                } else if !is_space(byte) {
                    self.state = if byte == b'/' {
                        State::InSpecialComment
                    } else {
                        State::InClosingTagName
                    };
                    self.section = at;
                }
            }
            State::InClosingTagName => {
                if ends_tag_section(byte) {
                    tree.close_name(&text[self.section..at], at)?;
                    self.state = State::AfterClosingTagName;
                    return Ok(at);
                }
            }
            State::AfterClosingTagName => {
                let Some(gt) = find(b'>') else {
                    return Ok(bytes.len());
                };
                self.text_from(gt + 1);
                return Ok(gt + 1);
            }
            State::BeforeAttributeName => match byte {
                b'>' => {
                    tree.open_end(at, false)?;
                    self.text_from(at + 1);
                }
                b'/' => self.state = State::InSelfClosingTag,
                _ if !is_space(byte) => {
                    self.state = State::InAttributeName;
                    self.section = at;
                }
                _ => {}
            },
            State::InSelfClosingTag => {
                if byte == b'>' {
                    tree.open_end(at, true)?;
                    self.text_from(at + 1);
                } else if !is_space(byte) {
                    self.state = State::BeforeAttributeName;
                    return Ok(at);
                }
            }
            State::InAttributeName => {
                if byte == b'=' || ends_tag_section(byte) {
                    tree.start = self.section;
                    self.state = State::AfterAttributeName;
                    return Ok(at);
                }
            }
            State::AfterAttributeName => match byte {
                b'=' => self.state = State::BeforeAttributeValue,
                b'/' | b'>' => {
                    self.state = State::BeforeAttributeName;
                    return Ok(at);
                }
                _ if !is_space(byte) => {
                    self.state = State::InAttributeName;
                    self.section = at;
                }
                _ => {}
            },
            State::BeforeAttributeValue => match byte {
                b'"' | b'\'' => {
                    self.state = State::InQuotedValue(byte);
                    self.section = at + 1;
                }
                _ if !is_space(byte) => {
                    self.state = State::InUnquotedValue;
                    self.section = at;
                    return Ok(at);
                }
                _ => {}
            },
            State::InQuotedValue(quote) => {
                let Some(close) = find(quote) else {
                    return Ok(bytes.len());
                };
                self.state = State::BeforeAttributeName;
                return Ok(close + 1);
            }
            State::InUnquotedValue => {
                if is_space(byte) || byte == b'>' {
                    self.state = State::BeforeAttributeName;
                    return Ok(at);
                }
            }
            State::BeforeDeclaration => {
                self.state = match byte {
                    b'[' => State::CdataSequence,
                    b'-' => State::BeforeComment,
                    _ => State::InDeclaration,
                };
                self.matched = 0;
            }
            State::CdataSequence => {
                const OPEN: &[u8] = b"CDATA[";
                if byte != OPEN[self.matched] {
                    self.matched = 0;
                    self.state = State::InDeclaration;
                    return Ok(at);
                }
                self.matched += 1;
                if self.matched == OPEN.len() {
                    self.state = State::InCdata;
                    self.matched = 0;
                    self.section = at + 1;
                }
            }
            State::InDeclaration => {
                let Some(gt) = find(b'>') else {
                    return Ok(bytes.len());
                };
                tree.declaration(gt)?;
                self.text_from(gt + 1);
                return Ok(gt + 1);
            }
            State::InProcessingInstruction => {
                if byte == b'?' {
                    self.matched = 1;
                } else if byte == b'>' && self.matched == 1 {
                    tree.instruction(at - 1)?;
                    self.matched = 0;
                    self.text_from(at + 1);
                } else if let Some(question) = find(b'?') {
                    self.matched = 1;
                    return Ok(question + 1);
                } else {
                    return Ok(bytes.len());
                }
            }
            State::BeforeComment => {
                if byte == b'-' {
                    self.state = State::InComment;
                    self.matched = 0;
                    self.section = at + 1;
                } else {
                    self.state = State::InDeclaration;
                }
            }
            State::InSpecialComment => {
                let Some(gt) = find(b'>') else {
                    return Ok(bytes.len());
                };
                tree.section(gt, false)?;
                self.text_from(gt + 1);
                return Ok(gt + 1);
            }
            State::InComment | State::InCdata => return self.terminator(tree, at),
        }
        Ok(at + 1)
    }

    /// `-->` or `--!>` of a comment, `]]>` of a CDATA section.
    fn terminator(&mut self, tree: &mut Tree, at: usize) -> Parsed<usize> {
        let bytes = tree.text.as_bytes();
        let byte = bytes[at];
        let cdata = self.state == State::InCdata;
        let sequence: &[u8] = if cdata { b"]]>" } else { b"--!>" };
        let mut emit = false;
        if !cdata && self.matched == 2 && byte == b'>' {
            emit = true;
        } else if !cdata && self.matched == sequence.len() - 1 && byte != b'>' {
            self.matched = usize::from(byte == b'-');
        } else if byte == sequence[self.matched] {
            self.matched += 1;
            emit = self.matched == sequence.len();
        } else if self.matched == 0 {
            let Some(next) = bytes[at + 1..].iter().position(|b| *b == sequence[0]) else {
                return Ok(bytes.len());
            };
            self.matched = 1;
            return Ok(at + next + 2);
        } else if byte != sequence[self.matched - 1] {
            self.matched = 0;
        }
        if emit {
            tree.section(at, cdata)?;
            self.matched = 0;
            self.text_from(at + 1);
        }
        Ok(at + 1)
    }

    /// What is left once the input ends.
    fn trailing(&self, tree: &mut Tree) -> Parsed {
        let len = tree.text.len();
        match self.state {
            State::InCdata if self.section < len => tree.section(len, true),
            State::InCdata => Ok(()),
            State::InComment => tree.section(len, false),
            State::InSpecialComment
            | State::BeforeComment
            | State::CdataSequence
            | State::InDeclaration => tree.chars(len),
            // A tag cut off by the end is dropped.
            State::InTagName
            | State::BeforeAttributeName
            | State::BeforeAttributeValue
            | State::AfterAttributeName
            | State::InAttributeName
            | State::InQuotedValue(_)
            | State::InUnquotedValue
            | State::InClosingTagName => Ok(()),
            _ if self.section < len => tree.chars(len),
            _ => Ok(()),
        }
    }
}

fn parse(text: &str) -> Parsed<Vec<Node<'_>>> {
    let mut tree = Tree {
        text,
        done: 0,
        start: 0,
        end: 0,
        ending: false,
        open_start: 0,
        names: Vec::new(),
        open_names: HashMap::new(),
        root: Vec::new(),
        stack: Vec::new(),
    };
    let mut tokenizer = Tokenizer {
        state: State::Text,
        section: 0,
        matched: 0,
    };
    let mut at = 0;
    while at < text.len() {
        at = tokenizer.step(&mut tree, at)?;
    }
    if tokenizer.state == State::Text && tokenizer.section < text.len() {
        tree.chars(text.len())?;
        tokenizer.section = text.len();
    }
    tree.ending = true;
    tokenizer.trailing(&mut tree)?;
    tree.finish()?;
    Ok(tree.root)
}

/// The app's one "is this XML": true only when every tag balances.
pub fn is_xml(text: &str) -> bool {
    parse(text).is_ok()
}

/// The web's `String.prototype.trim` set.
fn trimmed(text: &str) -> &str {
    text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// Each node on its own line when indented.
fn render(nodes: &[Node], mode: Mode, depth: usize, first: &mut bool, out: &mut dyn FnMut(&str)) {
    let line = |first: &mut bool, out: &mut dyn FnMut(&str), piece: &str| {
        if mode == Mode::Indented {
            if !*first {
                out("\n");
            }
            spaces(depth, &mut |piece| out(piece));
        }
        *first = false;
        out(piece);
    };
    for node in nodes {
        match node {
            Node::Text(raw) => {
                if raw.bytes().all(|b| b" \t\r\n".contains(&b)) {
                    continue;
                }
                let text = match mode {
                    Mode::Indented => trimmed(raw),
                    Mode::Compact => raw,
                };
                line(first, out, text);
            }
            Node::Raw(raw) => line(first, out, raw),
            Node::Element(element) => {
                line(first, out, element.open);
                if let Some(close) = element.close {
                    render(&element.children, mode, depth + 1, first, out);
                    line(first, out, close);
                }
            }
        }
    }
}

pub fn xml(text: &str, mode: Mode) -> Result<String, Reason> {
    let nodes = parse(text)?;
    bounded(|out| render(&nodes, mode, 0, &mut true, out))
}

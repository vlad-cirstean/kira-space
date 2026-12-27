//! One catalog message: its key, its text, and how the text is read.

/// A catalog entry. The build script writes one constant of this type per message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    key: &'static str,
    text: &'static str,
}

impl Message {
    pub const fn new(key: &'static str, text: &'static str) -> Self {
        Self { key, text }
    }

    pub const fn key(&self) -> &'static str {
        self.key
    }

    pub const fn text(&self) -> &'static str {
        self.text
    }
}

/// One piece of a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Text(String),
    Param(String),
}

/// Why a message text does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

/// Splits `a | b | c` at top level and reads `{name}` and the literal `{'@'}`.
pub(crate) fn parse(text: &str) -> Result<Vec<Vec<Part>>, ParseError> {
    let mut branches = vec![Vec::new()];
    let mut literal = String::new();
    let mut chars = text.chars().peekable();
    let flush = |literal: &mut String, branch: &mut Vec<Part>| {
        if !literal.is_empty() {
            branch.push(Part::Text(std::mem::take(literal)));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '|' => {
                let last = branches
                    .last_mut()
                    .ok_or_else(|| ParseError("no branch".into()))?;
                trim_end(&mut literal);
                flush(&mut literal, last);
                trim_branch(last);
                branches.push(Vec::new());
            }
            '{' if chars.peek() == Some(&'\'') => {
                chars.next();
                let mut quoted = String::new();
                loop {
                    match chars.next() {
                        Some('\'') if chars.peek() == Some(&'}') => {
                            chars.next();
                            break;
                        }
                        Some(other) => quoted.push(other),
                        None => return Err(ParseError(format!("unclosed literal in {text:?}"))),
                    }
                }
                literal.push_str(&quoted);
            }
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('{') | None => {
                            return Err(ParseError(format!("unclosed placeholder in {text:?}")));
                        }
                        Some(other) => name.push(other),
                    }
                }
                let name = name.trim();
                if name.is_empty() {
                    return Err(ParseError(format!("empty placeholder in {text:?}")));
                }
                let last = branches
                    .last_mut()
                    .ok_or_else(|| ParseError("no branch".into()))?;
                flush(&mut literal, last);
                last.push(Part::Param(name.to_owned()));
            }
            '}' => return Err(ParseError(format!("stray }} in {text:?}"))),
            other => literal.push(other),
        }
    }
    let last = branches
        .last_mut()
        .ok_or_else(|| ParseError("no branch".into()))?;
    flush(&mut literal, last);
    trim_branch(last);
    for branch in &mut branches {
        trim_start(branch);
    }
    Ok(branches)
}

fn trim_end(text: &mut String) {
    text.truncate(text.trim_end().len());
}

fn trim_branch(branch: &mut [Part]) {
    if let Some(Part::Text(text)) = branch.last_mut() {
        trim_end(text);
    }
}

fn trim_start(branch: &mut [Part]) {
    if let Some(Part::Text(text)) = branch.first_mut() {
        let rest = text.trim_start().to_owned();
        *text = rest;
    }
}

/// The branch a count picks: two branches split at one, three split at zero, one, more.
pub(crate) fn branch_index(count: i64, branches: usize) -> usize {
    let count = count.unsigned_abs();
    let index = if branches == 2 {
        usize::from(count != 1)
    } else if count == 0 {
        0
    } else {
        usize::try_from(count.min(2)).unwrap_or(2)
    };
    index.min(branches.saturating_sub(1))
}

/// Wraps each branch in brackets so untranslated text shows in a look check.
pub(crate) fn pseudo(text: &str) -> String {
    text.split('|')
        .map(|branch| format!("⟦{}⟧", branch.trim()))
        .collect::<Vec<_>>()
        .join(" | ")
}

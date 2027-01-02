//! A user's expression into the dialect of the `regex` libraries. The reference read file search
//! as Go's `regexp` and commit search as JavaScript's `RegExp` without the `u` flag.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::query::SearchError;

const DIGIT: &str = "0-9";
const WORD: &str = "0-9A-Za-z_";
const SPACE: &str = r"\t\n\f\r ";

/// One pass over a file search expression, read as Go's `regexp` reads it: `\b`, `\w`, `\d` and
/// `\s` are ASCII, `\Q…\E` is text, and a brace or bracket that makes no sense as syntax is itself.
pub(crate) fn go(pattern: &str) -> Result<String, SearchError> {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => rest = go_escape(&mut out, rest, false),
            '[' => rest = go_class(&mut out, rest)?,
            '{' if !repetition(rest) => out.push_str(r"\{"),
            c => out.push(c),
        }
    }
    Ok(out)
}

/// Writes the class whose `[` was just read and returns what follows it. Items are read as Go reads
/// them and every literal is escaped, so no `-`, `&&` or `~~` becomes an operator of `regex`.
fn go_class<'a>(out: &mut String, mut rest: &'a str) -> Result<&'a str, SearchError> {
    out.push('[');
    if let Some(after) = rest.strip_prefix('^') {
        out.push('^');
        rest = after;
    }
    // A `]` first in a class is itself.
    let mut first = true;
    while !rest.is_empty() {
        if !first && let Some(after) = rest.strip_prefix(']') {
            out.push(']');
            return Ok(after);
        }
        first = false;
        if let Some(length) = rest.strip_prefix('[').and_then(named_class) {
            out.push_str(&rest[..=length]);
            rest = &rest[length + 1..];
            continue;
        }
        if is_set(rest) {
            rest = go_escape(out, &rest[1..], true);
            continue;
        }
        rest = go_member(out, rest);
        // A `-` before the closing `]` is itself.
        let Some(high) = rest
            .strip_prefix('-')
            .filter(|high| !high.is_empty() && !high.starts_with(']'))
        else {
            continue;
        };
        if is_set(high) {
            return Err(SearchError::Pattern(
                "invalid character class range".to_owned(),
            ));
        }
        out.push('-');
        rest = go_member(out, high);
    }
    // Never closed: the library refuses it.
    Ok(rest)
}

/// Whether `rest` starts with an escape for a set of characters.
fn is_set(rest: &str) -> bool {
    rest.strip_prefix('\\')
        .is_some_and(|tail| tail.starts_with(['d', 'D', 'w', 'W', 's', 'S', 'p', 'P']))
}

/// Writes one character of a class, escaped or not, and returns what follows it.
fn go_member<'a>(out: &mut String, rest: &'a str) -> &'a str {
    if let Some(escaped) = rest.strip_prefix('\\') {
        return go_escape(out, escaped, true);
    }
    let mut chars = rest.chars();
    if let Some(c) = chars.next() {
        if "[]^-&~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    chars.as_str()
}

/// The length of a `:name:]` at the start of `rest`.
fn named_class(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix(':')?;
    let end = body.find(":]")?;
    let name = body[..end].strip_prefix('^').unwrap_or(&body[..end]);
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase())).then_some(end + 3)
}

/// Whether `rest`, after a `{`, is `n}`, `n,}` or `n,m}`.
fn repetition(rest: &str) -> bool {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let first = digits(rest);
    if first == 0 {
        return false;
    }
    let mut after = &rest[first..];
    if let Some(upper) = after.strip_prefix(',') {
        after = &upper[digits(upper)..];
    }
    after.starts_with('}')
}

/// Writes the escape whose `\` was just read and returns what follows it.
fn go_escape<'a>(out: &mut String, rest: &'a str, in_class: bool) -> &'a str {
    let Some(c) = rest.chars().next() else {
        out.push('\\');
        return rest;
    };
    let after = &rest[c.len_utf8()..];
    // Brackets around a set also make it one item inside a class. A negated set is written in
    // Unicode mode, so it never matches part of a character.
    let class = |out: &mut String, set: &str, negated: bool| {
        out.push_str(if negated { "[^" } else { "[" });
        out.push_str(set);
        out.push(']');
    };
    match c {
        'd' | 'D' => class(out, DIGIT, c == 'D'),
        'w' | 'W' => class(out, WORD, c == 'W'),
        's' | 'S' => class(out, SPACE, c == 'S'),
        'b' | 'B' if !in_class => {
            out.extend(['(', '?', '-', 'u', ':', '\\', c, ')']);
        }
        'Q' => {
            let (text, tail) = after.split_once(r"\E").unwrap_or((after, ""));
            out.push_str(&regex::escape(text));
            return tail;
        }
        // `\<` and `\>` are word edges to the library, text to the user.
        '<' | '>' => out.push(c),
        '0'..='7' => return go_octal(out, rest),
        // The brace of `\x{…}` or `\p{…}` belongs to the escape.
        'x' | 'p' | 'P' if after.starts_with('{') => {
            let end = after.find('}').map_or(after.len(), |at| at + 1);
            out.extend(['\\', c]);
            out.push_str(&after[..end]);
            return &after[end..];
        }
        c => out.extend(['\\', c]),
    }
    after
}

/// `\0`, `\12` or `\123`. A lone `\1` to `\7` would be a back reference, which is refused.
fn go_octal<'a>(out: &mut String, rest: &'a str) -> &'a str {
    let length = rest
        .bytes()
        .take(3)
        .take_while(|b| (b'0'..=b'7').contains(b))
        .count();
    let (digits, after) = rest.split_at(length);
    match u32::from_str_radix(digits, 8) {
        Ok(value) if length > 1 || digits == "0" => {
            out.push_str(&format!(r"\x{{{value:x}}}"));
        }
        _ => {
            out.push('\\');
            out.push_str(digits);
        }
    }
    after
}

type Ranges = Vec<(u32, u32)>;

const ECMA_DIGIT: &[(u32, u32)] = &[(0x30, 0x39)];
const ECMA_WORD: &[(u32, u32)] = &[(0x30, 0x39), (0x41, 0x5a), (0x5f, 0x5f), (0x61, 0x7a)];
/// JavaScript's white space and line terminators.
const ECMA_SPACE: &[(u32, u32)] = &[
    (0x09, 0x0d),
    (0x20, 0x20),
    (0xa0, 0xa0),
    (0x1680, 0x1680),
    (0x2000, 0x200a),
    (0x2028, 0x2029),
    (0x202f, 0x202f),
    (0x205f, 0x205f),
    (0x3000, 0x3000),
    (0xfeff, 0xfeff),
];
const LAST: u32 = char::MAX as u32;

const NEWER: [char; 8] = [
    '\u{277}', '\u{a7dd}', '\u{27c}', '\u{a7e2}', '\u{ab4b}', '\u{ab6c}', '\u{ab4c}', '\u{ab6d}',
];

/// The letter `c` counts as when case does not: its upper case, unless that is several letters or
/// an ASCII one for a letter outside ASCII. So `k` is not the Kelvin sign.
pub(crate) fn ecma_upper(c: char) -> char {
    // Above the first plane the reference folds nothing. The letters listed got their other case
    // in a Unicode version newer than the reference's.
    if c > '\u{ffff}' || NEWER.contains(&c) {
        return c;
    }
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(upper), None) if c.is_ascii() || !upper.is_ascii() => upper,
        _ => c,
    }
}

/// Every set of two or more characters that are one letter, and which set a character is in.
struct Folds {
    groups: Vec<Vec<char>>,
    of: HashMap<char, usize>,
}

static FOLDS: LazyLock<Folds> = LazyLock::new(|| {
    let mut by_upper: HashMap<char, Vec<char>> = HashMap::new();
    for c in (0..0x1_0000).filter_map(char::from_u32) {
        by_upper.entry(ecma_upper(c)).or_default().push(c);
    }
    let groups: Vec<Vec<char>> = by_upper.into_values().filter(|g| g.len() > 1).collect();
    let of = groups
        .iter()
        .enumerate()
        .flat_map(|(at, group)| group.iter().map(move |&c| (c, at)))
        .collect();
    Folds { groups, of }
});

/// One pass over a commit search expression, read as the reference read it: `\w`, `\d` and `\b`
/// are ASCII, `\s` is JavaScript's white space, and an escape with no meaning, `\p` among them, is
/// its letter. With `fold`, every letter and class is spelled out with the other cases it matches,
/// so the expression is compiled case-sensitive.
pub(crate) fn ecma(pattern: &str, fold: bool) -> Result<String, String> {
    let (groups, named) = captures(pattern);
    let mut ecma = Ecma {
        out: String::with_capacity(pattern.len()),
        fold,
        outer: Vec::new(),
        groups,
        named,
    };
    let mut rest = pattern;
    // The libraries take some counts the reference refused.
    let mut last = Last::Nothing;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let count = matches!(c, '*' | '+' | '?') || c == '{' && repetition(rest);
        last = match last {
            Last::Nothing | Last::Assertion if count => {
                return Err("quantifier following nothing".to_owned());
            }
            // A `?` after a count makes it lazy.
            Last::Count if c == '?' => Last::Lazy,
            Last::Count | Last::Lazy if count => {
                return Err("invalid nested repetition operator".to_owned());
            }
            _ if count => Last::Count,
            _ if matches!(c, '(' | '|') => Last::Nothing,
            _ if matches!(c, '^' | '$') => Last::Assertion,
            _ if c == '\\' && rest.starts_with(['b', 'B']) => Last::Assertion,
            _ => Last::Atom,
        };
        match c {
            '\\' => rest = ecma.escape(rest)?,
            '[' => rest = ecma.class(rest)?,
            '(' => rest = ecma.group(rest),
            '.' => ecma.out.push_str(r"[^\n\r\x{2028}\x{2029}]"),
            '{' if repetition(rest) => {
                // Digits and a comma up to the brace.
                let end = rest.find('}').map_or(rest.len(), |at| at + 1);
                let (low, high) = rest[..end - 1]
                    .split_once(',')
                    .unwrap_or((&rest[..end - 1], ""));
                if let (Ok(low), Ok(high)) = (low.parse::<u32>(), high.parse::<u32>())
                    && low > high
                {
                    return Err("invalid repeat count".to_owned());
                }
                ecma.out.push('{');
                ecma.out.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            ')' => {
                ecma.fold = ecma.outer.pop().unwrap_or(ecma.fold);
                ecma.out.push(c);
            }
            '|' | '*' | '+' | '?' | '^' | '$' => ecma.out.push(c),
            c => ecma.literal(c),
        }
    }
    Ok(ecma.out)
}

/// What a count would follow.
#[derive(Clone, Copy)]
enum Last {
    Nothing,
    Assertion,
    Atom,
    Count,
    Lazy,
}

/// How many groups capture, and whether one has a name.
fn captures(pattern: &str) -> (u32, bool) {
    let (mut count, mut named, mut in_class) = (0, false, false);
    let mut chars = pattern.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '[' => in_class = true,
            ']' => in_class = false,
            '(' if !in_class => {
                let rest = &pattern[at + 1..];
                if is_name(rest) {
                    (count, named) = (count + 1, true);
                } else if !rest.starts_with('?') {
                    count += 1;
                }
            }
            _ => {}
        }
    }
    (count, named)
}

/// The flags of `?flags)` or `?flags:` after a `(`, and which of the two ends them.
fn inline_flags(rest: &str) -> Option<(&str, char)> {
    let body = rest.strip_prefix('?')?;
    let at = body.find(|c: char| !(c.is_ascii_alphabetic() || c == '-'))?;
    let end = body[at..].chars().next()?;
    (at > 0 && matches!(end, ':' | ')')).then_some((&body[..at], end))
}

/// Whether `rest`, after a `(`, opens a named group.
fn is_name(rest: &str) -> bool {
    rest.strip_prefix("?<")
        .is_some_and(|name| !name.starts_with(['=', '!']))
}

/// One character or a set, as a class reads them.
enum Atom {
    Char(u32),
    Set(Ranges),
}

struct Ecma {
    out: String,
    fold: bool,
    /// `fold` outside each open group, which an inline flag may change.
    outer: Vec<bool>,
    groups: u32,
    named: bool,
}

impl Ecma {
    fn literal(&mut self, c: char) {
        match FOLDS.of.get(&c).filter(|_| self.fold) {
            Some(&group) => {
                self.out.push('[');
                for &member in &FOLDS.groups[group] {
                    push_code(&mut self.out, u32::from(member));
                }
                self.out.push(']');
            }
            None => self
                .out
                .push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }

    /// A code with no character, half of a surrogate pair, is in no text.
    fn code(&mut self, code: u32) {
        match char::from_u32(code) {
            Some(c) => self.literal(c),
            None => self.set(false, Vec::new()),
        }
    }

    fn set(&mut self, negated: bool, mut ranges: Ranges) {
        if self.fold {
            let more: Vec<(u32, u32)> = FOLDS
                .groups
                .iter()
                .filter(|group| {
                    group.iter().any(|&c| {
                        let c = u32::from(c);
                        ranges.iter().any(|&(low, high)| (low..=high).contains(&c))
                    })
                })
                .flatten()
                .map(|&c| (u32::from(c), u32::from(c)))
                .collect();
            ranges.extend(more);
        }
        let ranges = merge(ranges);
        // The library has no syntax for an empty class.
        let (negated, ranges) = if ranges.is_empty() {
            (!negated, vec![(0, LAST)])
        } else {
            (negated, ranges)
        };
        self.out.push_str(if negated { "[^" } else { "[" });
        for (low, high) in ranges {
            push_code(&mut self.out, low);
            if high != low {
                self.out.push('-');
                push_code(&mut self.out, high);
            }
        }
        self.out.push(']');
    }

    /// Copies what opens a group, so that no name or flag in it is read as text. The `i` flag is
    /// taken here, so that it folds as the reference did and not as the library does.
    fn group<'a>(&mut self, rest: &'a str) -> &'a str {
        if let Some((flags, end)) = inline_flags(rest) {
            let (on, off) = flags.split_once('-').unwrap_or((flags, ""));
            let fold = on.contains('i') || self.fold && !off.contains('i');
            let mut kept = flags.replace('i', "");
            if kept.ends_with('-') {
                kept.pop();
            }
            let after = &rest[flags.len() + 2..];
            if end == ':' {
                self.outer.push(self.fold);
                self.out.push_str(&format!("(?{kept}:"));
            } else if !kept.is_empty() {
                self.out.push_str(&format!("(?{kept})"));
            }
            self.fold = fold;
            return after;
        }
        let end = if is_name(rest) {
            rest.find('>')
        } else if rest.starts_with("?<") {
            Some(2)
        } else if rest.starts_with("?#") {
            // A comment has no body, so nothing is pushed for it.
            return rest.find(')').map_or("", |at| &rest[at + 1..]);
        } else if rest.starts_with('?') {
            Some(1)
        } else {
            None
        };
        self.outer.push(self.fold);
        self.out.push('(');
        let (opening, after) = rest.split_at(end.map_or(0, |at| at + 1).min(rest.len()));
        self.out.push_str(opening);
        after
    }

    /// Writes the escape whose `\` was just read, outside a class, and returns what follows it.
    fn escape<'a>(&mut self, rest: &'a str) -> Result<&'a str, String> {
        const WORD: &str = "[0-9A-Za-z_]";
        let Some(c) = rest.chars().next() else {
            return Err("pattern ends in a backslash".to_owned());
        };
        let after = &rest[c.len_utf8()..];
        match c {
            'b' => {
                self.out
                    .push_str(&format!("(?:(?<={WORD})(?!{WORD})|(?<!{WORD})(?={WORD}))"));
            }
            'B' => {
                self.out
                    .push_str(&format!("(?:(?<={WORD})(?={WORD})|(?<!{WORD})(?!{WORD}))"));
            }
            '1'..='9' => {
                let digits =
                    rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                if let Ok(group) = rest[..digits].parse::<u32>()
                    && group <= self.groups
                {
                    self.backreference(&format!("{group}"), &format!(r"\{group}"));
                    return Ok(&rest[digits..]);
                }
                let (atom, after) = ecma_atom(rest, false);
                self.atom(atom);
                return Ok(after);
            }
            'k' if self.named && after.starts_with('<') => {
                let end = after.find('>').map_or(after.len(), |at| at + 1);
                let name = &after[..end];
                self.backreference(name, &format!(r"\k{name}"));
                return Ok(&after[end..]);
            }
            _ => {
                let (atom, after) = ecma_atom(rest, false);
                self.atom(atom);
                return Ok(after);
            }
        }
        Ok(after)
    }

    /// A group that took no part matches as empty, where the library would fail.
    fn backreference(&mut self, group: &str, reference: &str) {
        let flag = if self.fold { "?i:" } else { "?:" };
        self.out
            .push_str(&format!("(?:(?({group})({flag}{reference})))"));
    }

    fn atom(&mut self, atom: Atom) {
        match atom {
            Atom::Char(code) => self.code(code),
            Atom::Set(ranges) => self.set(false, ranges),
        }
    }

    /// Writes the class whose `[` was just read and returns what follows it.
    fn class<'a>(&mut self, mut rest: &'a str) -> Result<&'a str, String> {
        let negated = rest.starts_with('^');
        if negated {
            rest = &rest[1..];
        }
        let mut ranges = Ranges::new();
        let add = |ranges: &mut Ranges, atom: Atom| match atom {
            Atom::Char(code) => ranges.push((code, code)),
            Atom::Set(set) => ranges.extend(set),
        };
        loop {
            if rest.is_empty() {
                return Err("unterminated [] set".to_owned());
            }
            // A `]` closes even as the first: `[]` holds nothing.
            if let Some(after) = rest.strip_prefix(']') {
                self.set(negated, ranges);
                return Ok(after);
            }
            let (low, after) = class_atom(rest);
            rest = after;
            let Some(high) = rest
                .strip_prefix('-')
                .filter(|high| !high.is_empty() && !high.starts_with(']'))
            else {
                add(&mut ranges, low);
                continue;
            };
            let (high, after) = class_atom(high);
            rest = after;
            match (low, high) {
                (Atom::Char(low), Atom::Char(high)) if low <= high => ranges.push((low, high)),
                (Atom::Char(_), Atom::Char(_)) => {
                    return Err("[x-y] range in reverse order".to_owned());
                }
                // A set cannot end a range, so all three are members.
                (low, high) => {
                    add(&mut ranges, low);
                    add(&mut ranges, Atom::Char(u32::from('-')));
                    add(&mut ranges, high);
                }
            }
        }
    }
}

fn class_atom(rest: &str) -> (Atom, &str) {
    let mut chars = rest.chars();
    match chars.next() {
        Some('\\') if !chars.as_str().is_empty() => ecma_atom(chars.as_str(), true),
        Some(c) => (Atom::Char(u32::from(c)), chars.as_str()),
        None => (Atom::Set(Ranges::new()), rest),
    }
}

/// The escape at the start of `rest`, which is not empty, and what follows it.
fn ecma_atom(rest: &str, in_class: bool) -> (Atom, &str) {
    let mut chars = rest.chars();
    let c = chars.next().unwrap_or('\\');
    let after = chars.as_str();
    let set = |ranges: &[(u32, u32)]| Atom::Set(ranges.to_vec());
    let hex = |text: &str, length: usize| {
        let digits = text.get(..length)?;
        digits
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
            .then_some(())?;
        u32::from_str_radix(digits, 16).ok()
    };
    let atom = match c {
        'd' => set(ECMA_DIGIT),
        'D' => Atom::Set(complement(ECMA_DIGIT)),
        'w' => set(ECMA_WORD),
        'W' => Atom::Set(complement(ECMA_WORD)),
        's' => set(ECMA_SPACE),
        'S' => Atom::Set(complement(ECMA_SPACE)),
        'b' if in_class => Atom::Char(0x08),
        't' => Atom::Char(0x09),
        'n' => Atom::Char(0x0a),
        'v' => Atom::Char(0x0b),
        'f' => Atom::Char(0x0c),
        'r' => Atom::Char(0x0d),
        'c' => {
            let control = after.bytes().next().filter(|&b| {
                b.is_ascii_alphabetic() || (in_class && (b.is_ascii_digit() || b == b'_'))
            });
            return match control {
                Some(b) => (Atom::Char(u32::from(b % 32)), &after[1..]),
                // The backslash is text and the `c` is read again.
                None => (Atom::Char(u32::from('\\')), rest),
            };
        }
        'x' => match hex(after, 2) {
            Some(code) => return (Atom::Char(code), &after[2..]),
            None => Atom::Char(u32::from(c)),
        },
        'u' => match hex(after, 4) {
            Some(high @ 0xd800..=0xdbff) => {
                let low = after[4..]
                    .strip_prefix(r"\u")
                    .and_then(|low| hex(low, 4))
                    .filter(|low| (0xdc00..=0xdfff).contains(low));
                return match low {
                    Some(low) => (
                        Atom::Char(0x1_0000 + ((high - 0xd800) << 10) + (low - 0xdc00)),
                        &after[10..],
                    ),
                    None => (Atom::Char(high), &after[4..]),
                };
            }
            Some(code) => return (Atom::Char(code), &after[4..]),
            None => Atom::Char(u32::from(c)),
        },
        '0'..='7' => {
            let mut code = 0;
            let mut length = 0;
            for digit in rest.chars().take(3).map_while(|d| d.to_digit(8)) {
                if code * 8 + digit > 0o377 {
                    break;
                }
                code = code * 8 + digit;
                length += 1;
            }
            return (Atom::Char(code), &rest[length..]);
        }
        c => Atom::Char(u32::from(c)),
    };
    (atom, after)
}

fn push_code(out: &mut String, code: u32) {
    out.push_str(&format!(r"\x{{{code:x}}}"));
}

/// Sorted and joined, with the surrogate codes, which the library refuses, left out.
fn merge(mut ranges: Ranges) -> Ranges {
    const HOLE: (u32, u32) = (0xd800, 0xdfff);
    ranges.sort_unstable();
    let mut joined: Ranges = Vec::with_capacity(ranges.len());
    for (low, high) in ranges {
        match joined.last_mut() {
            Some(last) if low <= last.1.saturating_add(1) => last.1 = last.1.max(high),
            _ => joined.push((low, high)),
        }
    }
    let mut out = Ranges::with_capacity(joined.len());
    for (low, high) in joined {
        if low < HOLE.0 {
            out.push((low, high.min(HOLE.0 - 1)));
        }
        if high > HOLE.1 {
            out.push((low.max(HOLE.1 + 1), high));
        }
    }
    out
}

/// Every code outside `ranges`, which are sorted and apart.
fn complement(ranges: &[(u32, u32)]) -> Ranges {
    let mut out = Ranges::new();
    let mut next = 0;
    for &(low, high) in ranges {
        if low > next {
            out.push((next, low - 1));
        }
        next = high + 1;
    }
    out.push((next, LAST));
    out
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;

//! The colours the web's Monaco lays over its token colours, which the tree-sitter grammars do
//! not give: every SQL token, brackets coloured by nesting depth, and the underline of a web
//! address.

mod words;

use std::ops::Range;
use std::rc::Rc;

use gpui::{Context, HighlightStyle, SharedString, UnderlineStyle, Window, px};
use gpui_component::highlighter::input_highlighter_factory;
use gpui_component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
    InputHighlighterFactory, Rope,
};
use kira_core::external::web_links;
use kira_ui::tokens::{Colour, colours, lengths, monaco};

use crate::EditorLanguage;
use crate::deferred::{Deferred, Shift};

/// One overlaid colour, by byte range. A list of them is ordered and does not overlap.
pub(crate) type Mark = (Range<usize>, Colour);

/// What a scan of the text finds.
#[derive(Default)]
struct Found {
    /// The coloured tokens.
    words: Vec<Mark>,
    /// Offsets of the brackets outside strings and comments.
    brackets: Vec<usize>,
}

/// The overlay of `text`. A language the web gives no bracket pairs has none.
pub(crate) fn marks(language: EditorLanguage, text: &str) -> Vec<Mark> {
    let mut found = Found::default();
    match language {
        EditorLanguage::Sql => sql(text.as_bytes(), &mut found),
        EditorLanguage::JavaScript => javascript(text.as_bytes(), &mut found),
        EditorLanguage::Yaml => yaml(text.as_bytes(), &mut found),
        EditorLanguage::Markdown => markdown(text, &mut found),
        EditorLanguage::Text
        | EditorLanguage::Json
        | EditorLanguage::Xml
        | EditorLanguage::Mongo
        | EditorLanguage::Redis => return Vec::new(),
    }
    let mut out = found.words;
    out.extend(paired(text.as_bytes(), &found.brackets));
    out.sort_by_key(|(range, _)| range.start);
    // `<=` is one run, as one Monaco token.
    out.dedup_by(|next, last| {
        let joins = last.0.end == next.0.start && last.1 == next.1;
        let word = joins && !is_bracket(text.as_bytes()[next.0.start]);
        if word {
            last.0.end = next.0.end;
        }
        word
    });
    out
}

fn is_bracket(byte: u8) -> bool {
    b"()[]{}".contains(&byte)
}

/// Colours each bracket by the depth of its pair. A closer pairs with the nearest opener of its
/// kind, which leaves the openers inside that pair without one; an unpaired bracket takes the
/// unexpected colour, and an unpaired opener still counts in the depth of what follows it.
fn paired(text: &[u8], at: &[usize]) -> Vec<Mark> {
    let cycle = monaco::BRACKET_DEPTH;
    let mut out: Vec<Mark> = at
        .iter()
        .map(|&i| (i..i + 1, monaco::BRACKET_UNEXPECTED))
        .collect();
    // The openers still open, as byte and place in `out`.
    let mut open: Vec<(u8, usize)> = Vec::new();
    for (n, &i) in at.iter().enumerate() {
        let opener = match text[i] {
            b')' => b'(',
            b']' => b'[',
            b'}' => b'{',
            byte => {
                open.push((byte, n));
                continue;
            }
        };
        if let Some(depth) = open.iter().rposition(|&(byte, _)| byte == opener) {
            let colour = cycle[depth % cycle.len()];
            out[open[depth].1].1 = colour;
            out[n].1 = colour;
            open.truncate(depth);
        }
    }
    out
}

/// The offset after the line `at` is on, short of its break.
fn line_end(text: &[u8], at: usize) -> usize {
    text[at..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(text.len(), |n| at + n)
}

/// The offset after the `/* */` comment or other block that `close` ends.
fn block_end(text: &[u8], from: usize, close: &[u8]) -> usize {
    text[from..]
        .windows(close.len())
        .position(|w| w == close)
        .map_or(text.len(), |n| from + n + close.len())
}

/// The offset after the string opened at `at` with a backslash escape, which its line ends.
fn quoted_end(text: &[u8], at: usize) -> usize {
    let quote = text[at];
    let mut i = at + 1;
    while i < text.len() && text[i] != b'\n' {
        match text[i] {
            b'\\' => i += 2,
            b if b == quote => return i + 1,
            _ => i += 1,
        }
    }
    i.min(text.len())
}

fn run(text: &[u8], mut at: usize, more: impl Fn(u8) -> bool) -> usize {
    while at < text.len() && more(text[at]) {
        at += 1;
    }
    at
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"_@#$".contains(&byte)
}

fn listed(list: &[&str], word: &[u8]) -> bool {
    let word = word.to_ascii_uppercase();
    list.binary_search_by(|at| at.as_bytes().cmp(&word)).is_ok()
}

/// Monaco's `sql` rules, in their order, coloured token by token: a half-typed statement keeps its
/// colours, which a parser's error recovery does not give. A quoted identifier holds no word or
/// operator, but its brackets count.
fn sql(text: &[u8], found: &mut Found) {
    let mut at = 0;
    // The closer of the quoted identifier the scan is in.
    let mut name = None;
    while at < text.len() {
        let byte = text[at];
        let next = text.get(at + 1).copied();
        if is_bracket(byte) && (name.is_none() || byte != b']') {
            found.brackets.push(at);
        }
        if let Some(close) = name {
            if byte == close && next == Some(close) {
                match close {
                    b']' => found.brackets.extend([at, at + 1]),
                    _ => found.words.push((at..at + 2, colours::SYNTAX_NAME)),
                }
                at += 2;
                continue;
            }
            if byte == close {
                name = None;
            }
            let width = match byte {
                0xf0.. => 4,
                0xe0.. => 3,
                0xc0.. => 2,
                _ => 1,
            };
            match byte {
                b']' if close == b']' => found.brackets.push(at),
                _ => found.words.push((at..at + width, colours::SYNTAX_NAME)),
            }
            at += width;
            continue;
        }
        let (end, colour) = match byte {
            b'-' if next == Some(b'-') => (line_end(text, at), Some(colours::SYNTAX_COMMENT)),
            b'/' if next == Some(b'*') => (
                block_end(text, at + 2, b"*/"),
                Some(colours::SYNTAX_COMMENT),
            ),
            b'\'' => (sql_string_end(text, at), Some(colours::SYNTAX_STRING)),
            b'N' | b'n' if next == Some(b'\'') => {
                (sql_string_end(text, at + 1), Some(colours::SYNTAX_STRING))
            }
            b'[' => {
                name = Some(b']');
                (at + 1, None)
            }
            b'"' => {
                name = Some(b'"');
                (at + 1, Some(colours::SYNTAX_NAME))
            }
            b'$' if next.is_some_and(|b| b.is_ascii_alphabetic() || b == b'_') => {
                let end = run(text, at + 1, is_word);
                let colour = match listed(words::PSEUDO_COLUMNS, &text[at..end]) {
                    true => monaco::SQL_PREDEFINED,
                    false => colours::SYNTAX_NAME,
                };
                (end, Some(colour))
            }
            b'0' if matches!(next, Some(b'x' | b'X')) => (
                run(text, at + 2, |b| b.is_ascii_hexdigit()),
                Some(colours::SYNTAX_NUMBER),
            ),
            b'$' => (
                run(text, at + 1, |b| b"+-.".contains(&b) || b.is_ascii_digit()),
                Some(colours::SYNTAX_NUMBER),
            ),
            b'0'..=b'9' => (sql_number_end(text, at), Some(colours::SYNTAX_NUMBER)),
            b'.' if next.is_some_and(|b| b.is_ascii_digit()) => {
                (sql_number_end(text, at), Some(colours::SYNTAX_NUMBER))
            }
            b';' | b',' | b'.' => (at + 1, Some(colours::SYNTAX_PUNCTUATION)),
            b if is_word(b) => {
                let end = run(text, at, is_word);
                (end, Some(sql_word(&text[at..end])))
            }
            b if b"<>=!%&+-*/|~^".contains(&b) => (at + 1, Some(monaco::SQL_OPERATOR)),
            _ => (at + 1, None),
        };
        if let Some(colour) = colour {
            found.words.push((at..end, colour));
        }
        at = end;
    }
}

fn sql_word(word: &[u8]) -> Colour {
    if listed(words::OPERATORS, word) {
        monaco::SQL_OPERATOR
    } else if listed(words::PREDEFINED, word) {
        monaco::SQL_PREDEFINED
    } else if listed(words::KEYWORDS, word) {
        colours::SYNTAX_KEYWORD
    } else {
        colours::SYNTAX_NAME
    }
}

/// The offset after the SQL string whose quote is at `at`; `''` stands for a quote.
fn sql_string_end(text: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    while i < text.len() {
        if text[i] == b'\'' {
            if text.get(i + 1) != Some(&b'\'') {
                return i + 1;
            }
            i += 1;
        }
        i += 1;
    }
    i
}

fn sql_number_end(text: &[u8], at: usize) -> usize {
    let digits = |from| run(text, from, |b| b.is_ascii_digit());
    let mut end = digits(at);
    if text.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        let from = end + 1 + sign;
        if text.get(from).is_some_and(u8::is_ascii_digit) {
            end = digits(from);
        }
    }
    end
}

fn javascript(text: &[u8], found: &mut Found) {
    let mut at = 0;
    // The braces open inside each `${` of the templates the scan is in.
    let mut holes: Vec<usize> = Vec::new();
    // Whether a `/` here starts an expression, so a regular expression.
    let mut operand = true;
    while at < text.len() {
        let byte = text[at];
        let next = text.get(at + 1).copied();
        match byte {
            b'/' if next == Some(b'/') => at = line_end(text, at),
            b'/' if next == Some(b'*') => at = block_end(text, at + 2, b"*/"),
            b'/' if operand => {
                at = regex_end(text, at);
                operand = false;
            }
            b'\'' | b'"' => {
                at = quoted_end(text, at);
                operand = false;
            }
            b'`' => (at, operand) = template(text, at + 1, found, &mut holes),
            b'}' if holes.last() == Some(&0) => {
                holes.pop();
                found.brackets.push(at);
                (at, operand) = template(text, at + 1, found, &mut holes);
            }
            b if is_word(b) => {
                let end = run(text, at, is_word);
                operand = matches!(
                    &text[at..end],
                    b"return" | b"typeof" | b"case" | b"yield" | b"await"
                );
                at = end;
            }
            b if b.is_ascii_whitespace() => at += 1,
            _ => {
                if is_bracket(byte) {
                    found.brackets.push(at);
                }
                if let Some(depth) = holes.last_mut() {
                    match byte {
                        b'{' => *depth += 1,
                        b'}' => *depth -= 1,
                        _ => {}
                    }
                }
                operand = !b")]}".contains(&byte);
                at += 1;
            }
        }
    }
}

/// Reads a template from `at` to its end or its next `${`, whose brace counts. Returns where the
/// code goes on and whether it starts an expression there.
fn template(
    text: &[u8],
    mut at: usize,
    found: &mut Found,
    holes: &mut Vec<usize>,
) -> (usize, bool) {
    while at < text.len() {
        match text[at] {
            b'\\' => at += 2,
            b'`' => return (at + 1, false),
            b'$' if text.get(at + 1) == Some(&b'{') => {
                found.brackets.push(at + 1);
                holes.push(0);
                return (at + 2, true);
            }
            _ => at += 1,
        }
    }
    (text.len(), false)
}

/// The offset after the regular expression at `at`.
fn regex_end(text: &[u8], at: usize) -> usize {
    let mut i = at + 1;
    let mut class = false;
    while i < text.len() && text[i] != b'\n' {
        match text[i] {
            b'\\' => i += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => return i + 1,
            _ => {}
        }
        i += 1;
    }
    i.min(text.len())
}

/// A plain scalar is one string to Monaco, brackets and all: only a flow collection's `[` and
/// `{`, where a value starts, and their closers are brackets.
fn yaml(text: &[u8], found: &mut Found) {
    let (mut at, mut flow) = (0, 0usize);
    let mut value = true;
    // The indent of the line, and of the `|` or `>` block the scan is in.
    let (mut indent, mut block) = (0, None);
    let mut head = true;
    while at < text.len() {
        let byte = text[at];
        if head {
            let from = run(text, at, |b| b == b' ');
            indent = from - at;
            at = from;
            head = false;
            if block.is_some_and(|of| indent > of || text.get(at) == Some(&b'\n')) {
                at = line_end(text, at);
            } else {
                block = None;
            }
            continue;
        }
        let spaced = text.get(at + 1).is_none_or(u8::is_ascii_whitespace);
        match byte {
            b'\n' => {
                head = true;
                value = true;
                at += 1;
            }
            b' ' | b'\t' | b'\r' => at += 1,
            b'#' if at == 0 || text[at - 1].is_ascii_whitespace() => at = line_end(text, at),
            b'[' | b'{' if value || flow > 0 => {
                flow += 1;
                found.brackets.push(at);
                value = true;
                at += 1;
            }
            b']' | b'}' if flow > 0 => {
                flow -= 1;
                found.brackets.push(at);
                value = false;
                at += 1;
            }
            b',' if flow > 0 => {
                value = true;
                at += 1;
            }
            b':' | b'-' | b'?' if spaced => {
                value = true;
                at += 1;
            }
            b'\'' | b'"' if value => {
                at = quoted_end(text, at);
                value = false;
            }
            b'|' | b'>' if value && flow == 0 => {
                block = Some(indent);
                at = line_end(text, at);
            }
            _ => {
                // A plain scalar, up to a comment, a key's colon or the flow's punctuation.
                at += 1;
                while at < text.len() && text[at] != b'\n' {
                    let gap = |i: usize| text.get(i).is_none_or(u8::is_ascii_whitespace);
                    let ends = (text[at] == b':' && gap(at + 1))
                        || (text[at] == b'#' && gap(at - 1))
                        || (flow > 0 && b",]}".contains(&text[at]));
                    if ends {
                        break;
                    }
                    at += 1;
                }
                value = false;
            }
        }
    }
}

/// Prose counts its round brackets alone: the rest is link syntax, a string to Monaco. A fenced
/// block counts all of them.
fn markdown(text: &str, found: &mut Found) {
    let bytes = text.as_bytes();
    let (mut at, mut fenced) = (0, false);
    while at < bytes.len() {
        let head = at == 0 || bytes[at - 1] == b'\n';
        if head && text[at..].trim_start_matches(' ').starts_with("```") {
            fenced = !fenced;
            at = line_end(bytes, at);
            continue;
        }
        if !fenced && bytes[at..].starts_with(b"<!--") {
            at = block_end(bytes, at + 4, b"-->");
            continue;
        }
        if !fenced && bytes[at..].starts_with(b"](") {
            let end = line_end(bytes, at);
            at = bytes[at..end]
                .iter()
                .position(|&b| b == b')')
                .map_or(end, |n| at + n + 1);
            continue;
        }
        let counted = match fenced {
            true => is_bracket(bytes[at]),
            false => b"()".contains(&bytes[at]),
        };
        if counted {
            found.brackets.push(at);
        }
        at += 1;
    }
}

/// `base` with the colour of each mark over it.
pub(crate) fn lay(
    base: Vec<(Range<usize>, HighlightStyle)>,
    marks: &[Mark],
) -> Vec<(Range<usize>, HighlightStyle)> {
    over(base, marks, |style, colour| {
        style.color = Some(colour.hsla())
    })
}

/// `base` with each web address underlined, as Monaco draws it in every language.
fn underlined(
    base: Vec<(Range<usize>, HighlightStyle)>,
    links: &[(Range<usize>, ())],
) -> Vec<(Range<usize>, HighlightStyle)> {
    over(base, links, |style, ()| {
        style.underline = Some(UnderlineStyle {
            thickness: px(lengths::BORDER_WIDTH),
            ..UnderlineStyle::default()
        });
    })
}

/// `base`, whose runs cover their range whole, restyled where a mark lies. The marks are ordered
/// and do not overlap.
fn over<T>(
    base: Vec<(Range<usize>, HighlightStyle)>,
    marks: &[(Range<usize>, T)],
    restyle: impl Fn(&mut HighlightStyle, &T),
) -> Vec<(Range<usize>, HighlightStyle)> {
    let Some(start) = base.first().map(|(range, _)| range.start) else {
        return base;
    };
    let mut next = marks.partition_point(|(range, _)| range.end <= start);
    if next == marks.len() {
        return base;
    }
    let mut out = Vec::with_capacity(base.len());
    for (range, style) in base {
        let mut at = range.start;
        while let Some((mark, with)) = marks.get(next) {
            if mark.start >= range.end {
                break;
            }
            let (from, to) = (mark.start.max(at), mark.end.min(range.end));
            if from > at {
                out.push((at..from, style));
            }
            if to > from {
                let mut restyled = style;
                restyle(&mut restyled, with);
                out.push((from..to, restyled));
                at = to;
            }
            if mark.end > range.end {
                break;
            }
            next += 1;
        }
        if at < range.end {
            out.push((at..range.end, style));
        }
    }
    out
}

/// What lies over the library's colours.
#[derive(Default)]
struct Overlay {
    marks: Vec<Mark>,
    links: Vec<(Range<usize>, ())>,
}

impl Overlay {
    fn of(language: EditorLanguage, text: &str) -> Self {
        Self {
            marks: marks(language, text),
            links: web_links(text).into_iter().map(|at| (at, ())).collect(),
        }
    }
}

impl Shift for Overlay {
    fn shift(&mut self, edit: InputEdit) {
        self.marks.shift(edit);
        self.links.shift(edit);
    }
}

/// The library's highlighter of a language with the overlay on it.
struct Marked {
    inner: Box<dyn InputHighlighter>,
    language: EditorLanguage,
    overlay: Deferred<Overlay>,
}

impl Marked {
    fn new(inner: Box<dyn InputHighlighter>, language: EditorLanguage) -> Self {
        Self {
            inner,
            language,
            overlay: Deferred::default(),
        }
    }

    fn rescan(
        &mut self,
        edits: impl Iterator<Item = InputEdit>,
        text: &Rope,
        cx: &mut Context<EditorState>,
    ) {
        let language = self.language;
        let scan = move |text: &Rope| Overlay::of(language, &text.to_string());
        self.overlay.update(edits, text, scan, cx);
    }
}

impl InputHighlighter for Marked {
    fn language(&self) -> SharedString {
        self.inner.language()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.inner.update(edit, text, folding, window, cx);
        // Without an edit there is nothing to move the marks by.
        if edit.is_none() {
            self.overlay.clear();
        }
        self.rescan(edit.into_iter(), text, cx);
    }

    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        self.inner.update_batch(edits, folding, window, cx);
        if let Some((_, text)) = edits.last() {
            self.rescan(edits.iter().map(|(edit, _)| *edit), text, cx);
        }
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let inner = self.inner.styles(range, resolver);
        match self.overlay.marks().as_ref() {
            Some(overlay) => underlined(lay(inner, &overlay.marks), &overlay.links),
            None => inner,
        }
    }

    fn fold_ranges(&self, text: &Rope) -> Vec<FoldRange> {
        self.inner.fold_ranges(text)
    }

    fn fold_ranges_for_edit(&self, range: Range<usize>, text: &Rope) -> Vec<FoldRange> {
        self.inner.fold_ranges_for_edit(range, text)
    }
}

/// Plain text, which the library gives no highlighter: one bare run for the overlay to lie on.
struct Bare;

impl InputHighlighter for Bare {
    fn language(&self) -> SharedString {
        "text".into()
    }

    fn update(
        &mut self,
        _: Option<InputEdit>,
        _: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
    }

    fn styles(
        &self,
        range: &Range<usize>,
        _: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        vec![(range.clone(), HighlightStyle::default())]
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }

    fn fold_ranges_for_edit(&self, _: Range<usize>, _: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

/// What an editor of `language` highlights with: the library's highlighter, under the overlay.
pub(crate) fn factory(language: EditorLanguage) -> InputHighlighterFactory {
    let library = input_highlighter_factory();
    Rc::new(move |name| {
        let plain = || {
            (language == EditorLanguage::Text).then(|| Box::new(Bare) as Box<dyn InputHighlighter>)
        };
        library(name)
            .or_else(plain)
            .map(|inner| Box::new(Marked::new(inner, language)) as Box<dyn InputHighlighter>)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred::{SCAN_DEBOUNCE, SYNC_SCAN_MAX_BYTES};

    /// Each mark's text and a letter of its colour: the depths 1 to 3, unexpected, operator,
    /// built-in, keyword, number.
    fn named(language: EditorLanguage, text: &str) -> String {
        let [a, b, c] = monaco::BRACKET_DEPTH;
        let names = [
            (a, '1'),
            (b, '2'),
            (c, '3'),
            (monaco::BRACKET_UNEXPECTED, 'x'),
            (monaco::SQL_OPERATOR, 'o'),
            (monaco::SQL_PREDEFINED, 'p'),
            (colours::SYNTAX_KEYWORD, 'k'),
            (colours::SYNTAX_NUMBER, 'n'),
        ];
        let name = |of| names.iter().find(|(colour, _)| *colour == of).map(|n| n.1);
        // Names, strings, comments and punctuation take token colours the cases do not list.
        marks(language, text)
            .into_iter()
            .filter(|(_, colour)| name(*colour).is_some())
            .map(|(range, colour)| format!("{}{}", &text[range], name(colour).unwrap_or('?')))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Every expectation is what the web's Monaco draws for the same text.
    #[test]
    fn the_overlay_is_monacos() {
        use EditorLanguage::{JavaScript, Json, Markdown, Sql, Yaml};
        for (language, text, want) in [
            (
                Sql,
                "count(*) a NOT NULL <= 'b(' -- (c)",
                "countp (1 *o )1 NOTo NULLo <=o",
            ),
            // A statement the grammar cannot parse keeps every line's colours.
            (
                Sql,
                "select 1 as a,\nselect 2 as b",
                "selectk 1n ask selectk 2n ask",
            ),
            (Sql, "{ [ ( ) }", "{1 [x (3 )3 }1"),
            (Sql, "( ) ) ( )", "(1 )1 )x (1 )1"),
            (Sql, "\"n[\" [x (] y )", "[x [2 (x ]2 )x"),
            (JavaScript, "`t ( ${f([1])} )`; /a(/", "{1 (2 [3 ]3 )2 }1"),
            (Yaml, "a: it's (x) [y]\nb: [ {c: (1)} ]", "[1 {2 }2 ]1"),
            (Markdown, "[a](b) (c) {d}", "(1 )1"),
            (Json, "[{}]", ""),
        ] {
            assert_eq!(named(language, text), want, "{text}");
        }
    }

    #[gpui::test]
    fn a_large_text_is_scanned_off_the_edit(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;

        cx.update(gpui_component::init);
        let cx = cx.add_empty_window();
        let state = cx.update(|window, cx| cx.new(|cx| EditorState::new(window, cx)));
        let mut marked = Marked::new(Box::new(Bare), EditorLanguage::Sql);
        let large = "select 1;\n".repeat(SYNC_SCAN_MAX_BYTES / 10 + 1);
        let feed = |marked: &mut Marked, edit, text: &str, cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                state.update(cx, |_, cx| {
                    marked.update(edit, &Rope::from(text), false, window, cx);
                });
            });
        };
        let shown = |marked: &Marked, want: &[Mark]| {
            let overlay = marked.overlay.marks();
            overlay.as_ref().is_some_and(|o| o.marks == want)
        };
        let first_mark =
            |marked: &Marked| marked.overlay.marks().as_ref().unwrap().marks[0].0.clone();
        let insert = |typed: &str| {
            let point = gpui_component::input::Point::new(0, 0);
            Some(InputEdit {
                start_byte: 0,
                old_end_byte: 0,
                new_end_byte: typed.len(),
                start_position: point,
                old_end_position: point,
                new_end_position: point,
            })
        };
        let of = |text: &str| Overlay::of(EditorLanguage::Sql, text).marks;

        feed(&mut marked, insert(&large), &large, cx);
        assert!(marked.overlay.marks().is_none());
        cx.run_until_parked();
        assert!(shown(&marked, &of(&large)));

        // Until the scan lands the old marks sit on their own text. A later edit drops it.
        let first = format!("x {large}");
        feed(&mut marked, insert("x "), &first, cx);
        let second = format!("-- {first}");
        feed(&mut marked, insert("-- "), &second, cx);
        assert_eq!(first_mark(&marked), 5..11);
        cx.run_until_parked();
        assert_eq!(first_mark(&marked), 5..11);
        cx.executor().advance_clock(SCAN_DEBOUNCE);
        cx.run_until_parked();
        assert!(shown(&marked, &of(&second)));

        // A text back under the cap is scanned within the edit.
        feed(&mut marked, insert("x "), &first, cx);
        feed(&mut marked, insert(""), "select 2", cx);
        assert!(shown(&marked, &of("select 2")));
        cx.executor().advance_clock(SCAN_DEBOUNCE);
        cx.run_until_parked();
        assert!(shown(&marked, &of("select 2")));
    }

    #[test]
    fn the_word_lists_are_sorted() {
        for list in [
            words::OPERATORS,
            words::PREDEFINED,
            words::PSEUDO_COLUMNS,
            words::KEYWORDS,
        ] {
            assert!(list.is_sorted());
        }
    }
}

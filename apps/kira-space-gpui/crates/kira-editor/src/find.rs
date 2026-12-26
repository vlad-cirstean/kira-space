//! Find: text plus three toggles as one pattern, and the walk over its matches. Offsets are bytes.

use std::ops::Range;

use kira_core::search_pattern::search_pattern;
use regex::Regex;

use crate::edit::Edit;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindQuery {
    pub text: String,
    pub match_case: bool,
    /// Ignored by a regular expression, which states its own boundaries.
    pub whole_word: bool,
    pub regex: bool,
}

impl FindQuery {
    fn compile(&self) -> Result<Regex, regex::Error> {
        search_pattern(&self.text, self.match_case, self.whole_word, self.regex)
    }

    /// Whether the text is an expression that does not compile.
    pub fn invalid(&self) -> bool {
        !self.text.is_empty() && self.compile().is_err()
    }

    /// Every match of `doc`, empty ones skipped. `None` for an expression that does not compile,
    /// which a half typed one does not.
    pub fn matches(&self, doc: &str) -> Option<Vec<Range<usize>>> {
        if self.text.is_empty() {
            return Some(Vec::new());
        }
        let pattern = self.compile().ok()?;
        Some(
            pattern
                .find_iter(doc)
                .filter(|m| !m.is_empty())
                .map(|m| m.range())
                .collect(),
        )
    }
}

/// The text that replaces the match of `query` at `at`. A regular expression expands Monaco's
/// `$1`..`$99`, `$&`, `$$`, `\n`, `\t` and `\\`; anything else is written as typed.
fn expand(captures: &regex::Captures<'_>, with: &str) -> String {
    let mut out = String::new();
    let mut rest = with.chars().peekable();
    while let Some(c) = rest.next() {
        match (c, rest.peek().copied()) {
            ('\\', Some(next @ ('n' | 't' | '\\'))) => {
                rest.next();
                out.push(match next {
                    'n' => '\n',
                    't' => '\t',
                    other => other,
                });
            }
            ('$', Some('$')) => {
                rest.next();
                out.push('$');
            }
            ('$', Some('&')) => {
                rest.next();
                out.push_str(&captures[0]);
            }
            ('$', Some(digit)) if digit.is_ascii_digit() => {
                rest.next();
                let mut group = digit.to_digit(10).unwrap_or_default() as usize;
                if let Some(two) = rest
                    .peek()
                    .and_then(|d| d.to_digit(10))
                    .map(|d| group * 10 + d as usize)
                    .filter(|two| *two < captures.len())
                {
                    rest.next();
                    group = two;
                }
                if group < captures.len() {
                    out.push_str(captures.get(group).map_or("", |m| m.as_str()));
                } else {
                    out.push('$');
                    out.push(digit);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The text of each of `matches` in `doc` after replacing it by `with`.
pub(crate) fn replacements(
    query: &FindQuery,
    doc: &str,
    matches: &[Range<usize>],
    with: &str,
) -> Vec<String> {
    let pattern = query.regex.then(|| query.compile().ok()).flatten();
    matches
        .iter()
        .map(|at| {
            pattern
                .as_ref()
                .and_then(|p| p.captures_at(doc, at.start))
                .map_or_else(|| with.to_owned(), |found| expand(&found, with))
        })
        .collect()
}

/// One edit over the span of `matches` that replaces each, with the offset `cursor` moves to.
pub(crate) fn replace_all(
    query: &FindQuery,
    doc: &str,
    matches: &[Range<usize>],
    with: &str,
    cursor: usize,
) -> Option<Edit> {
    let span = matches.first()?.start..matches.last()?.end;
    let (mut text, mut from) = (String::new(), span.start);
    let mut moved = cursor;
    for (at, new) in matches.iter().zip(replacements(query, doc, matches, with)) {
        text.push_str(&doc[from..at.start]);
        text.push_str(&new);
        from = at.end;
        if at.end <= cursor {
            moved = moved + new.len() - at.len();
        } else if at.start < cursor {
            moved = moved - (cursor - at.start) + new.len();
        }
    }
    Some(Edit {
        range: span,
        text,
        select: moved..moved,
    })
}

/// The matches of one query and the one the bar points at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Walk {
    pub matches: Vec<Range<usize>>,
    pub current: usize,
}

impl Walk {
    /// Points at the first match at or after `from`, wrapping.
    pub(crate) fn new(matches: Vec<Range<usize>>, from: usize) -> Self {
        let current = matches.iter().position(|m| m.start >= from).unwrap_or(0);
        Self { matches, current }
    }

    pub(crate) fn step(&mut self, forward: bool) {
        let len = self.matches.len();
        if len > 0 {
            self.current = (self.current + if forward { 1 } else { len - 1 }) % len;
        }
    }

    pub(crate) fn at(&self) -> Option<&Range<usize>> {
        self.matches.get(self.current)
    }

    /// "3/7", or "0/0" without a match.
    pub(crate) fn counter(&self) -> String {
        let shown = self.at().map_or(0, |_| self.current + 1);
        format!("{shown}/{}", self.matches.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str, match_case: bool, whole_word: bool, regex: bool) -> FindQuery {
        FindQuery {
            text: text.to_owned(),
            match_case,
            whole_word,
            regex,
        }
    }

    #[test]
    fn toggles_shape_the_pattern() {
        let doc = "Id id_2 id. a.c abc";
        let all = |q: FindQuery| q.matches(doc).map(|m| m.len());
        assert_eq!(all(query("id", false, false, false)), Some(3));
        assert_eq!(all(query("id", true, false, false)), Some(2));
        assert_eq!(all(query("id", false, true, false)), Some(2));
        assert_eq!(all(query("a.c", false, false, false)), Some(1));
        assert_eq!(all(query("a.c", false, false, true)), Some(2));
        assert_eq!(all(query("x*", false, false, true)), Some(0));
        assert_eq!(all(query("[", false, false, true)), None);
        assert_eq!(all(query("", false, false, true)), Some(0));
    }

    #[test]
    fn replace_all_expands_groups_and_keeps_the_caret() {
        let doc = "a=1; b=2; c";
        let regex = query(r"(\w)=(\d)", false, false, true);
        let matches = regex.matches(doc).unwrap();
        let edit = replace_all(&regex, doc, &matches, r"$2=$1$$\t$&", doc.len()).unwrap();
        assert_eq!(edit.text, "1=a$\ta=1; 2=b$\tb=2");
        assert_eq!(edit.range, 0..8);
        assert_eq!(edit.select.start, edit.text.len() + 3);
        let plain = query("b=2", false, false, false);
        let matches = plain.matches(doc).unwrap();
        let edit = replace_all(&plain, doc, &matches, "$1", 6).unwrap();
        assert_eq!((edit.text.as_str(), edit.select.start), ("$1", 7));
    }

    #[test]
    fn walk_starts_at_the_caret_and_wraps() {
        let mut walk = Walk::new(vec![0..1, 4..5, 8..9], 4);
        assert_eq!(walk.counter(), "2/3");
        walk.step(true);
        walk.step(true);
        assert_eq!(walk.at(), Some(&(0..1)));
        walk.step(false);
        assert_eq!(walk.counter(), "3/3");
        assert_eq!(Walk::new(std::iter::once(0..1).collect(), 9).current, 0);
        let mut none = Walk::new(Vec::new(), 0);
        none.step(false);
        assert_eq!(none.counter(), "0/0");
    }
}

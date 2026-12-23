//! Find: text plus three toggles as one pattern, and the walk over its matches. Offsets are bytes.

use std::ops::Range;

use regex::{Regex, RegexBuilder};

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
        let pattern = if self.regex {
            self.text.clone()
        } else if self.whole_word {
            // ASCII boundaries, as the web's expression has them.
            format!(r"(?-u:\b){}(?-u:\b)", regex::escape(&self.text))
        } else {
            regex::escape(&self.text)
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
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

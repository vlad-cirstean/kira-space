//! Search over a loaded page, one chunk of rows at a time so a large page never stalls a frame.

use std::collections::HashSet;
use std::ops::Range;

use regex::{Regex, RegexBuilder};

const CHUNK_ROWS: usize = 2000;
/// Frame cost follows cells, not rows.
const CELL_BUDGET: usize = CHUNK_ROWS * 2;
const MAX_MATCHES: usize = 50_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
}

impl Query {
    /// The one place text and toggles become a pattern; the error is for the find bar to show.
    pub fn compile(&self) -> Result<Regex, String> {
        let pattern = if self.regex {
            self.text.clone()
        } else if self.whole_word {
            format!(r"\b{}\b", regex::escape(&self.text))
        } else {
            regex::escape(&self.text)
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub row: usize,
    /// Index into the page's columns, not the displayed order.
    pub column: usize,
}

/// A scan in progress or done.
#[derive(Debug)]
pub struct Scan {
    pattern: Regex,
    next: usize,
    /// Capped; `total` and `rows` are not.
    pub matches: Vec<Found>,
    pub total: usize,
    /// Ascending rows with a match.
    pub rows: Vec<usize>,
    cells: HashSet<(usize, usize)>,
    pub done: bool,
}

impl Scan {
    /// `None` for an empty query.
    pub fn new(query: &Query) -> Result<Option<Self>, String> {
        if query.text.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            pattern: query.compile()?,
            next: 0,
            matches: Vec::new(),
            total: 0,
            rows: Vec::new(),
            cells: HashSet::new(),
            done: false,
        }))
    }

    /// Scans the next chunk. `shown` gives the text a cell displays, so a masked value is
    /// searched as its mask.
    pub fn step(
        &mut self,
        rows: usize,
        columns: usize,
        shown: impl Fn(usize, usize) -> Option<String>,
    ) {
        let chunk = CELL_BUDGET.div_ceil(columns.max(1)).clamp(1, CHUNK_ROWS);
        let end = rows.min(self.next + chunk);
        for row in self.next..end {
            let mut hit = false;
            for column in 0..columns {
                let Some(text) = shown(row, column) else {
                    continue;
                };
                let count = self.pattern.find_iter(&text).count();
                if count == 0 {
                    continue;
                }
                hit = true;
                self.total += count;
                if self.matches.len() < MAX_MATCHES {
                    let room = MAX_MATCHES - self.matches.len();
                    let found = Found { row, column };
                    self.matches
                        .extend(std::iter::repeat_n(found, count.min(room)));
                    self.cells.insert((row, column));
                }
            }
            if hit {
                self.rows.push(row);
            }
        }
        self.next = end;
        self.done = end >= rows;
    }

    /// The byte ranges of `text` the query matches.
    pub fn ranges<'a>(&'a self, text: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        let found = self.pattern.find_iter(text).filter(|m| !m.is_empty());
        found.map(|m| m.range())
    }

    pub fn has(&self, row: usize, column: usize) -> bool {
        self.cells.contains(&(row, column))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toggles combine as in the web: a literal query is escaped, whole word bounds it.
    #[test]
    fn toggles_build_the_pattern() {
        let mut query = Query {
            text: "a.b".into(),
            ..Query::default()
        };
        assert!(query.compile().unwrap().is_match("A.B"));
        assert!(!query.compile().unwrap().is_match("axb"));
        query.whole_word = true;
        query.match_case = true;
        assert!(!query.compile().unwrap().is_match("A.B"));
        assert!(!query.compile().unwrap().is_match("xa.b"));
        query.regex = true;
        query.text = "(".into();
        assert!(query.compile().is_err());
    }
}

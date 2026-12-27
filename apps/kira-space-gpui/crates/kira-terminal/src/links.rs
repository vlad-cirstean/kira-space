//! The links under a cell: an OSC 8 hyperlink, a plain http(s) URL, or a file path candidate of
//! the cell's logical line.

use std::sync::LazyLock;

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;
use kira_core::external::is_web_url;
use regex::Regex;

use crate::paths::{self, PathMatch};
use crate::screen::Proxy;

/// A span of cells, both ends included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub start: Point,
    pub end: Point,
}

impl Span {
    pub(crate) fn contains(&self, at: Point) -> bool {
        self.start <= at && at <= self.end
    }
}

/// A candidate of the line, not yet checked against the file system.
#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub found: PathMatch,
    pub span: Span,
}

/// The text of a logical line, with the cell of each byte.
struct Line {
    text: String,
    /// `(byte offset, first cell, last cell)` per char.
    cells: Vec<(usize, Point, Point)>,
}

impl Line {
    fn read(term: &Term<Proxy>, at: Point) -> Self {
        let (start, end) = (term.line_search_left(at), term.line_search_right(at));
        let mut line = Self {
            text: String::new(),
            cells: Vec::new(),
        };
        let grid = term.grid();
        let mut row = start.line;
        while row <= end.line {
            for column in 0..term.columns() {
                let point = Point::new(row, Column(column));
                let cell = &grid[point];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                let last = if cell.flags.contains(Flags::WIDE_CHAR) {
                    Point::new(row, Column(column + 1))
                } else {
                    point
                };
                line.cells.push((line.text.len(), point, last));
                line.text.push(if cell.c == '\t' { ' ' } else { cell.c });
            }
            row += 1;
        }
        let trimmed = line.text.trim_end().len();
        line.text.truncate(trimmed);
        line.cells.retain(|c| c.0 < trimmed);
        line
    }

    fn span(&self, start: usize, end: usize) -> Option<Span> {
        let first = self.cells.iter().find(|c| c.0 >= start)?;
        let last = self.cells.iter().rev().find(|c| c.0 < end)?;
        Some(Span {
            start: first.1,
            end: last.2,
        })
    }
}

static URL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("https?://[^\\s\"'<>`]+").ok());

/// The web link at `at`.
pub(crate) fn web_at(term: &Term<Proxy>, at: Point) -> Option<(String, Span)> {
    if let Some(link) = term.grid()[at].hyperlink() {
        if !is_web_url(link.uri()) {
            return None;
        }
        let same = |column: usize| {
            term.grid()[Point::new(at.line, Column(column))]
                .hyperlink()
                .is_some_and(|other| other == link)
        };
        let mut start = at.column.0;
        while start > 0 && same(start - 1) {
            start -= 1;
        }
        let mut end = at.column.0;
        while end + 1 < term.columns() && same(end + 1) {
            end += 1;
        }
        let span = Span {
            start: Point::new(at.line, Column(start)),
            end: Point::new(at.line, Column(end)),
        };
        return Some((link.uri().to_owned(), span));
    }
    let line = Line::read(term, at);
    URL.as_ref()?.find_iter(&line.text).find_map(|found| {
        let uri = found
            .as_str()
            .trim_end_matches(['.', ',', ';', ':', ')', ']']);
        let span = line.span(found.start(), found.start() + uri.len())?;
        (span.contains(at) && is_web_url(uri)).then(|| (uri.to_owned(), span))
    })
}

/// Where the logical line under `at` starts and what it says: links resolved for it hold only
/// while both stay.
pub(crate) fn line_key(term: &Term<Proxy>, at: Point) -> (Point, String) {
    (term.line_search_left(at), Line::read(term, at).text)
}

/// The file candidates of the logical line under `at`.
pub(crate) fn files_at(term: &Term<Proxy>, at: Point) -> Vec<Candidate> {
    let line = Line::read(term, at);
    paths::find_file_paths(&line.text)
        .into_iter()
        .filter_map(|found| {
            let span = line.span(found.start, found.end)?;
            Some(Candidate { found, span })
        })
        .collect()
}

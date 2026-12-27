//! Problems named by line, as marks on the editor's text.

use std::ops::Range;

use crate::service::{Diagnostic, Diagnostics, Severity};

/// One problem at the 1-based `line` and `col`; column 1 marks the whole line.
pub struct ProblemMark {
    pub line: i64,
    pub col: i64,
    pub message: String,
}

/// Errors underlined from their column to the line's end.
pub struct ProblemMarks(pub Vec<ProblemMark>);

impl Diagnostics for ProblemMarks {
    fn diagnose(&self, text: &str) -> Vec<Diagnostic> {
        self.0
            .iter()
            .map(|problem| Diagnostic {
                range: line_range(text, problem.line, problem.col),
                message: problem.message.clone(),
                severity: Severity::Error,
            })
            .collect()
    }
}

/// Both numbers clamped into the text: a line past the end is the last one.
fn line_range(text: &str, line: i64, col: i64) -> Range<usize> {
    let lines = usize::try_from(line.max(1)).unwrap_or(1);
    let (mut start, mut end, mut found) = (0, 0, "");
    for each in text.split_inclusive('\n').take(lines) {
        (start, found) = (end, each.trim_end_matches('\n'));
        end += each.len();
    }
    let skip = usize::try_from(col.max(1) - 1).unwrap_or(0);
    let offset = found
        .char_indices()
        .nth(skip)
        .map_or(found.len(), |(offset, _)| offset);
    start + offset..start + found.len()
}

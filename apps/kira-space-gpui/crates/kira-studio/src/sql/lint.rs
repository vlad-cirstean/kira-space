//! Lexical diagnostics: unterminated spans and unbalanced parentheses.

use super::lex::{LexOptions, SpanKind, scan_span};

/// What is wrong; the view words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LintKind {
    UnterminatedComment,
    UnterminatedString,
    UnterminatedDollarQuote,
    UnterminatedIdentifier,
    UnmatchedParenthesis,
    UnbalancedParenthesis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LintIssue {
    pub from: usize,
    pub to: usize,
    pub kind: LintKind,
}

fn parenthesis(at: usize, kind: LintKind) -> LintIssue {
    LintIssue {
        from: at,
        to: at + 1,
        kind,
    }
}

pub fn lint_sql(source: &str, options: &LexOptions) -> Vec<LintIssue> {
    let bytes = source.as_bytes();
    let mut issues = Vec::new();
    let mut open = Vec::new();
    let unbalanced = |open: &mut Vec<usize>, issues: &mut Vec<LintIssue>| {
        issues.extend(
            open.drain(..)
                .map(|at| parenthesis(at, LintKind::UnbalancedParenthesis)),
        );
    };
    let mut i = 0;
    while i < bytes.len() {
        if let Some(span) = scan_span(source, i, options) {
            if !span.closed {
                let kind = match span.kind {
                    SpanKind::BlockComment => LintKind::UnterminatedComment,
                    SpanKind::DollarQuote => LintKind::UnterminatedDollarQuote,
                    SpanKind::BracketIdent | SpanKind::Quote(b'`') => {
                        LintKind::UnterminatedIdentifier
                    }
                    SpanKind::Quote(_) | SpanKind::LineComment => LintKind::UnterminatedString,
                };
                issues.push(LintIssue {
                    from: span.start,
                    to: span.end,
                    kind,
                });
                break;
            }
            i = span.end;
            continue;
        }
        match bytes[i] {
            b'(' => open.push(i),
            b')' => {
                if open.pop().is_none() {
                    issues.push(parenthesis(i, LintKind::UnmatchedParenthesis));
                }
            }
            // A statement boundary: an open parenthesis is that statement's defect.
            b';' => unbalanced(&mut open, &mut issues),
            _ => {}
        }
        i += 1;
    }
    unbalanced(&mut open, &mut issues);
    issues
}

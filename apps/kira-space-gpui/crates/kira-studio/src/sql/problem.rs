//! One finding in a document, worded from the catalog by whoever draws it.

use std::ops::Range;

use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::shared;

use super::{LexOptions, LintKind, lint_sql};

#[derive(Clone, Debug)]
pub struct Problem {
    pub range: Range<usize>,
    pub warning: bool,
    pub message: Message,
    pub params: Vec<(&'static str, Arg)>,
}

impl Problem {
    pub fn error(range: Range<usize>, message: Message) -> Self {
        Self {
            range,
            warning: false,
            message,
            params: Vec::new(),
        }
    }

    #[must_use]
    pub fn warning(mut self) -> Self {
        self.warning = true;
        self
    }

    #[must_use]
    pub fn with(mut self, name: &'static str, value: impl Into<Arg>) -> Self {
        self.params.push((name, value.into()));
        self
    }
}

/// The lexical findings of `source`: unterminated runs and unbalanced parentheses.
pub fn lexical_problems(source: &str, options: &LexOptions) -> Vec<Problem> {
    lint_sql(source, options)
        .into_iter()
        .map(|issue| {
            let message = match issue.kind {
                LintKind::UnterminatedComment => shared::SQL_LINT_UNTERMINATED_BLOCK_COMMENT_ERROR,
                LintKind::UnterminatedString => shared::SQL_LINT_UNTERMINATED_STRING_ERROR,
                LintKind::UnterminatedDollarQuote => {
                    shared::SQL_LINT_UNTERMINATED_DOLLAR_QUOTE_ERROR
                }
                LintKind::UnterminatedIdentifier => shared::SQL_LINT_UNTERMINATED_IDENTIFIER_ERROR,
                LintKind::UnmatchedParenthesis => shared::SQL_LINT_UNMATCHED_PARENTHESIS_ERROR,
                LintKind::UnbalancedParenthesis => shared::SQL_LINT_UNBALANCED_PARENTHESIS_ERROR,
            };
            Problem::error(issue.from..issue.to, message)
        })
        .collect()
}

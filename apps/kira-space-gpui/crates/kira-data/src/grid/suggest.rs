//! Columns and keywords offered under the WHERE and ORDER BY boxes.

use gpui::{App, Context, SharedString, WeakEntity};
use kira_studio::sql::{SqlDialect, ident_needs_quoting, quote_ident};
use kira_ui::forms::{Offer, Offers, SuggestSource, rank};

use crate::grid::DataView;

const WHERE_KEYWORDS: [&str; 12] = [
    "AND",
    "OR",
    "NOT",
    "NULL",
    "IS NULL",
    "IS NOT NULL",
    "IN",
    "LIKE",
    "BETWEEN",
    "EXISTS",
    "TRUE",
    "FALSE",
];
const WHERE_KEYWORDS_POSTGRES: [&str; 2] = ["ILIKE", "SIMILAR TO"];
const ORDER_BY_KEYWORDS: [&str; 2] = ["ASC", "DESC"];
const ORDER_BY_KEYWORDS_POSTGRES: [&str; 2] = ["NULLS FIRST", "NULLS LAST"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Where,
    OrderBy,
}

pub(super) struct QuerySource {
    pub(super) view: WeakEntity<DataView>,
    pub(super) field: Field,
}

impl SuggestSource for QuerySource {
    fn offers(&self, text: &str, caret: usize, all: bool, cx: &mut App) -> Option<Offers> {
        let field = self.field;
        let offers = self
            .view
            .update(cx, |view, cx| view.offers(field, cx))
            .ok()?;
        let from = word_start(text, caret);
        let offers = if all {
            offers
        } else {
            rank(offers, &text[from..caret])
        };
        Some(Offers { from, offers })
    }
}

fn offer(label: &str, detail: &str, kind: &'static str, insert: String) -> Offer {
    Offer {
        detail: Some(SharedString::from(detail.to_owned())),
        kind: Some(kind.into()),
        insert: insert.into(),
        ..Offer::new(label.to_owned())
    }
}

/// Where the identifier ending at `caret` starts.
fn word_start(text: &str, caret: usize) -> usize {
    text[..caret]
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
        .map_or(0, |at| {
            at + text[at..].chars().next().map_or(1, char::len_utf8)
        })
}

impl DataView {
    fn offers(&self, field: Field, cx: &mut Context<Self>) -> Vec<Offer> {
        let dialect = self.sql_writer(cx).0;
        // The description also holds the columns the projection hides.
        let columns: Vec<(&str, &str)> = match (&self.meta, &self.rows) {
            (Some(meta), _) => meta
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.data_type.as_str()))
                .collect(),
            (None, Some(rows)) => rows
                .page()
                .columns
                .iter()
                .map(|c| (c.name.as_str(), c.data_type.as_str()))
                .collect(),
            (None, None) => Vec::new(),
        };
        let (keywords, postgres): (&[&str], &[&str]) = match field {
            Field::Where => (&WHERE_KEYWORDS, &WHERE_KEYWORDS_POSTGRES),
            Field::OrderBy => (&ORDER_BY_KEYWORDS, &ORDER_BY_KEYWORDS_POSTGRES),
        };
        let postgres = if dialect == Some(SqlDialect::Postgres) {
            postgres
        } else {
            &[]
        };
        let columns = columns.into_iter().map(|(name, data_type)| {
            let insert = if ident_needs_quoting(name) {
                quote_ident(dialect, name)
            } else {
                name.to_owned()
            };
            offer(name, data_type, "symbol-field", insert)
        });
        let keywords = keywords
            .iter()
            .chain(postgres)
            .map(|word| offer(word, "keyword", "symbol-keyword", (*word).to_owned()));
        columns.chain(keywords).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_at_the_caret_is_an_identifier_run() {
        assert_eq!(word_start("quantity > 1 AND pr", 19), 17);
        assert_eq!(word_start("a.b", 3), 0);
        assert_eq!(word_start("é(na", 5), 3);
    }
}

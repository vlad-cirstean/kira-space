//! The row and cell menu entries that write SQL: copy as INSERT and filter by value.

use gpui::{App, Context};
use kira_grid::SqlWriter;
use kira_studio::connections::Connections;
use kira_studio::path;
use kira_studio::sql::{SqlDialect, quote_ident, quote_literal};

use super::DataView;

/// Path kinds that are part of a table's name in a statement.
const QUALIFIED: [&str; 4] = ["schema", "table", "view", "matview"];

pub(super) struct Writer(pub(super) Option<SqlDialect>);

impl SqlWriter for Writer {
    fn ident(&self, name: &str) -> String {
        quote_ident(self.0, name)
    }

    fn literal(&self, value: &str) -> String {
        quote_literal(self.0, value)
    }

    fn binary(&self, hex: &str) -> String {
        match self.0 {
            Some(SqlDialect::Postgres) => format!("'\\x{hex}'"),
            Some(SqlDialect::Clickhouse) => format!("unhex('{hex}')"),
            _ => format!("X'{hex}'"),
        }
    }
}

pub(super) fn qualified_name(table: &str) -> String {
    table
        .split('/')
        .filter_map(|segment| segment.split_once(':'))
        .filter(|(kind, _)| QUALIFIED.contains(kind))
        .map(|(_, name)| path::decode(name))
        .collect::<Vec<_>>()
        .join(".")
}

impl DataView {
    pub(super) fn sql_writer(&self, cx: &mut App) -> Writer {
        let all = Connections::shared(cx);
        let record = all.read(cx).record(&self.connection_id);
        Writer(record.and_then(|r| SqlDialect::of_kind(&r.kind)))
    }

    /// The condition that keeps the rows holding this cell's value. `None` when the grid has no
    /// whole value to compare with, or a mask hides it from the filter box.
    pub(super) fn value_filter(
        &self,
        row: usize,
        column: usize,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let name = self.column_name(column)?;
        let value = self.value_at(row, column);
        if value != self.shown_at(row, column) || self.is_cut(row, column) {
            return None;
        }
        let writer = self.sql_writer(cx);
        let name = writer.ident(&name);
        Some(match value {
            Some(value) => format!("{name} = {}", writer.literal(&value)),
            None => format!("{name} IS NULL"),
        })
    }

    /// Whether the cell holds only a prefix of its value.
    pub(super) fn is_cut(&self, row: usize, column: usize) -> bool {
        let Some((rows, source)) = self.source_column(column) else {
            return false;
        };
        let page = rows.page();
        let staged = page.columns.get(source).is_some_and(|c| {
            row < page.row_count && self.pending.staged(&rows, row, &c.name).is_some()
        });
        !staged
            && row < page.row_count
            && page.chunks.get(source).is_some_and(|c| c.is_truncated(row))
    }
}

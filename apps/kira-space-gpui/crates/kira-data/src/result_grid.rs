//! A read-only result grid's copy menus and the cell its editor shows: the console's and the
//! proof window's.

use std::rc::Rc;

use gpui::{App, Div, Entity, ParentElement as _, Styled as _, div};
use gpui_component::ActiveTheme as _;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_grid::{
    GridView, RowSnapshot, Selection, disambiguate_names, rows_to_csv, rows_to_json, rows_to_tsv,
};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::beautify;
use kira_studio::page::TabularPage;
use serde_json::{Value, json};

use crate::celleditor::Selected;
use crate::view::{copy_item, say};

/// The grid in the data font, which its cells and header inherit.
pub(crate) fn framed(grid: &Entity<GridView>, cx: &App) -> Div {
    div()
        .size_full()
        .font_family(cx.theme().mono_font_family.clone())
        .child(grid.clone())
}

fn snapshots(
    grid: &Entity<GridView>,
    page: &TabularPage,
    rows: &[u64],
    columns: &[usize],
    cx: &App,
) -> Vec<RowSnapshot> {
    let source = grid.read(cx).source().clone();
    let names: Vec<&str> = columns
        .iter()
        .filter_map(|&c| Some(source.columns().get(c)?.key.as_ref()))
        .collect();
    let names = disambiguate_names(&names);
    rows.iter()
        // A filtered grid draws other rows than the page holds there.
        .filter_map(|&row| usize::try_from(source.record(row)).ok())
        .map(|row| {
            let mut snapshot = RowSnapshot {
                columns: names.clone(),
                ..RowSnapshot::default()
            };
            for (&column, name) in columns.iter().zip(&names) {
                let chunk = page.chunks.get(column);
                let value = chunk
                    .filter(|c| row < page.row_count && !c.is_null(row))
                    .map(|c| c.text(row).into_owned());
                if chunk.is_some_and(|c| row < page.row_count && c.is_truncated(row)) {
                    snapshot.truncated.insert(name.clone());
                }
                if chunk.is_some_and(|c| row < page.row_count && c.is_binary(row)) {
                    snapshot.binary.insert(name.clone());
                }
                snapshot.values.push(value);
            }
            snapshot
        })
        .collect()
}

/// The web's menus by what is selected: one cell, a range, or whole rows.
pub(crate) fn cell_items(
    grid: &Entity<GridView>,
    page: &TabularPage,
    row: u64,
    column: usize,
    cx: &App,
) -> Vec<MenuItem> {
    let view = grid.read(cx);
    let selection = view.selection().clone();
    let count = view.source().columns().len();
    let rows = selection.rows(view.source().row_count());
    let columns = selection.columns(count);
    if matches!(selection, Selection::Columns { .. }) {
        return column_items(grid, page, column, cx).unwrap_or_default();
    }
    let single = rows.len() <= 1 && columns.len() <= 1;
    let (rows, columns) = if single {
        (vec![row], vec![column])
    } else {
        (rows, columns)
    };
    let picked = Rc::new(snapshots(grid, page, &rows, &columns, cx));
    let of = |format: fn(&[RowSnapshot]) -> String| {
        let picked = picked.clone();
        move || format(&picked)
    };
    if matches!(selection, Selection::Rows { .. }) {
        let formats = vec![
            copy_item(
                "copy-rows-tsv",
                studio::COPY_FORMAT_TSV_LABEL,
                studio::COPY_TSV_ANNOUNCE,
                of(rows_to_tsv),
                cx,
            ),
            copy_item(
                "copy-rows-csv",
                studio::COPY_FORMAT_CSV_LABEL,
                studio::COPY_CSV_ANNOUNCE,
                of(rows_to_csv),
                cx,
            ),
            copy_item(
                "copy-rows-json",
                common::COPY_FORMAT_JSON_LABEL,
                common::COPY_COPIED_JSON_ANNOUNCE,
                of(rows_to_json),
                cx,
            ),
        ];
        vec![MenuItem::Submenu {
            entry: Entry {
                id: "copy-rows".into(),
                label: say(studio::COPY_ROWS_LABEL, cx),
                ..Entry::default()
            },
            items: formats,
        }]
    } else {
        let mut items = vec![copy_item(
            "copy",
            common::ACTION_COPY_LABEL,
            if single {
                studio::COPY_CELL_ANNOUNCE
            } else {
                studio::COPY_SELECTION_ANNOUNCE
            },
            of(rows_to_tsv),
            cx,
        )];
        if single {
            let picked = picked.clone();
            items.push(copy_item(
                "copy-with-header",
                studio::COPY_WITH_HEADER_LABEL,
                studio::COPY_WITH_HEADER_ANNOUNCE,
                move || {
                    let header = picked.first().map(|r| r.columns.join("\t"));
                    let tsv = rows_to_tsv(&picked);
                    format!("{}\n{tsv}", header.unwrap_or_default())
                },
                cx,
            ));
        } else {
            items.push(copy_item(
                "copy-as-csv",
                studio::COPY_AS_CSV_LABEL,
                studio::COPY_CSV_ANNOUNCE,
                of(rows_to_csv),
                cx,
            ));
        }
        let json = picked.clone();
        items.push(copy_item(
            "copy-as-json",
            common::ACTION_COPY_AS_JSON_LABEL,
            common::COPY_COPIED_JSON_ANNOUNCE,
            // One cell copies as the bare JSON value.
            move || match json.first() {
                Some(row) if single => {
                    let value = row.values.first().and_then(Option::as_ref);
                    serde_json::to_string(&value).unwrap_or_default()
                }
                _ => rows_to_json(&json),
            },
            cx,
        ));
        items
    }
}

/// The whole shown column; `None` past the last.
pub(crate) fn column_items(
    grid: &Entity<GridView>,
    page: &TabularPage,
    column: usize,
    cx: &App,
) -> Option<Vec<MenuItem>> {
    let source = grid.read(cx).source().clone();
    let name = source.columns().get(column)?.title.to_string();
    let rows: Vec<u64> = (0..source.row_count()).collect();
    let picked = snapshots(grid, page, &rows, &[column], cx);
    Some(vec![
        copy_item(
            "copy-column",
            studio::COPY_COLUMN_LABEL,
            studio::COPY_COLUMN_ANNOUNCE,
            move || rows_to_tsv(&picked),
            cx,
        ),
        copy_item(
            "copy-column-name",
            studio::COPY_COLUMN_NAME_LABEL,
            studio::COPY_COLUMN_NAME_ANNOUNCE,
            move || name.clone(),
            cx,
        ),
    ])
}

fn entry_json((field, value): (String, String)) -> String {
    let mut entry = serde_json::Map::new();
    entry.insert(field, Value::from(value));
    beautify::pretty_json(&json!(entry).to_string())
}

/// A key-value row's menu: that row as JSON, or every one of `rows`.
pub(crate) fn entry_items(
    pair: Rc<dyn Fn(usize) -> (String, String)>,
    rows: Vec<usize>,
    row: usize,
    cx: &App,
) -> Vec<MenuItem> {
    let one = {
        let pair = pair.clone();
        copy_item(
            "copy-as-json",
            common::ACTION_COPY_AS_JSON_LABEL,
            common::COPY_COPIED_JSON_ANNOUNCE,
            move || entry_json(pair(row)),
            cx,
        )
    };
    let all = copy_item(
        "copy-all-as-json",
        studio::COPY_ALL_AS_JSON_LABEL,
        studio::COPY_ALL_AS_JSON_ANNOUNCE,
        move || {
            let entries: Vec<String> = rows.iter().map(|&row| entry_json(pair(row))).collect();
            format!("[{}]", entries.join(",\n"))
        },
        cx,
    );
    vec![one, all]
}

/// Page row `row`, as the read-only cell editor shows it.
pub(crate) fn cell_at(
    connection_id: &str,
    path: &str,
    page: &Rc<TabularPage>,
    row: usize,
    column: usize,
) -> Option<Selected> {
    let described = page.columns.get(column)?;
    let chunk = page.chunks.get(column)?;
    if row >= page.row_count {
        return None;
    }
    let value = (!chunk.is_null(row)).then(|| chunk.text(row).into_owned());
    let cell = Selected::of(connection_id, path, page, (row, column), described, value);
    Some(Selected {
        truncated: chunk.is_truncated(row),
        ..cell
    })
}

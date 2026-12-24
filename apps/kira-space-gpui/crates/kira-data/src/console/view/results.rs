//! The result strip over one grid, and what the grid copies.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, StatefulInteractiveElement as _, Styled as _, Window, div,
    relative,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_menu;
use kira_grid::{
    RowSnapshot, Selection, disambiguate_names, rows_to_csv, rows_to_json, rows_to_tsv,
};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::connections::Connections;
use kira_studio::view_op::Status;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert};
use kira_ui::overlay::tooltip_card;
use kira_ui::{icon, mark, text};

use super::ConsoleView;
use crate::console::run::{Body, ResultSet, Results};
use crate::doc_list::DocList as _;
use crate::find;
use crate::view::copy_item;
use crate::view::{self, say, say_with};

impl ConsoleView {
    fn close_results(&mut self, close: impl FnOnce(&mut Results<Body>), cx: &mut Context<Self>) {
        close(&mut self.run.results);
        self.show_active(cx);
    }

    fn chip_menu(
        &mut self,
        seq: u64,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.run.results.items();
        let alone = items.len() < 2;
        let last = items.last().is_some_and(|r| r.seq == seq);
        let view = cx.entity();
        let entry = |id: &'static str,
                     label: Message,
                     disabled: bool,
                     close: fn(&mut Results<Body>, u64)| {
            let view = view.clone();
            let entry = Entry {
                id: id.into(),
                label: say(label, cx),
                disabled,
                ..Entry::default()
            };
            MenuItem::item(entry, move |cx| {
                view.update(cx, |view, cx| view.close_results(|r| close(r, seq), cx));
            })
        };
        let items = vec![
            entry("close", common::ACTION_CLOSE_LABEL, false, Results::close),
            entry(
                "close-other-results",
                common::ACTION_CLOSE_OTHERS_LABEL,
                alone,
                Results::close_others,
            ),
            entry(
                "close-results-to-the-right",
                common::ACTION_CLOSE_TO_THE_RIGHT_LABEL,
                last,
                Results::close_to_the_right,
            ),
        ];
        open_menu(window, at, items, cx);
    }

    fn chip(&self, at: usize, seq: u64, shown: bool, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let select = view.clone();
        let label = say_with(
            studio::CONSOLE_RESULT_TAB_LABEL,
            &[("n", Arg::from(at as i64 + 1))],
            cx,
        );
        let close = action_button("console-result-close")
            .icon("close")
            .variant(ButtonVariant::Toolbar)
            .on_press(move |_, cx| {
                view.update(cx, |view, cx| {
                    view.close_results(|results| results.close(seq), cx);
                });
            });
        let planned = self
            .run
            .results
            .items()
            .iter()
            .any(|r| r.seq == seq && matches!(r.page, Body::Plan(_)));
        let listed = self
            .run
            .results
            .items()
            .iter()
            .any(|r| r.seq == seq && r.page.documents().is_some());
        let keyed = self
            .run
            .results
            .items()
            .iter()
            .any(|r| r.seq == seq && matches!(r.page, Body::KeyValue(_)));
        let name = div()
            .id(("console-result", seq))
            .flex()
            .items_center()
            .gap_1()
            .children(planned.then(|| icon("list-tree")))
            .children(listed.then(|| icon("json")))
            .children(keyed.then(|| icon("symbol-key")))
            .child(text(label))
            .on_click(move |_, _, cx| {
                select.update(cx, |view, cx| {
                    view.run.results.select(seq);
                    view.show_active(cx);
                });
            });
        let chip = div().flex().items_center().gap_1().child(name).child(close);
        let chip = mark("console-result-tab", chip).data("active", shown.to_string());
        let chip = if shown {
            chip.data("class", "is-active")
        } else {
            chip
        };
        let (middle, menu) = (cx.entity(), cx.entity());
        div()
            .id(("console-result-chip", seq))
            .flex_none()
            .on_mouse_down(MouseButton::Middle, move |_, _, cx| {
                middle.update(cx, |view, cx| {
                    view.close_results(|results| results.close(seq), cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                menu.update(cx, |view, cx| {
                    view.chip_menu(seq, event.position, window, cx);
                });
            })
            .child(chip)
            .into_any_element()
    }

    pub(super) fn results(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.run.results.active().map(|r| r.seq);
        let items: Vec<u64> = self.run.results.items().iter().map(|r| r.seq).collect();
        let mut strip = div()
            .id("console-result-strip")
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .min_w_0()
            .overflow_x_scroll();
        for (at, &seq) in items.iter().enumerate() {
            strip = strip.child(self.chip(at, seq, Some(seq) == active, cx));
        }
        let status = match self.run.status() {
            Status::Loading => Some(say(common::STATE_RUNNING_STATUS, cx).to_string()),
            Status::Cancelled => Some(say(common::CANCELLED_STATUS, cx).to_string()),
            Status::Idle => Some(say_with(
                studio::CONSOLE_STATUS_RESULTS_STATUS,
                &[("count", Arg::from(items.len() as i64))],
                cx,
            )),
            Status::Error => None,
        };
        if let Some(status) = status {
            strip = strip.child(mark("console-status", div().ml_auto().child(text(status))));
        }
        if self.docs().is_some() {
            let all = |id: &'static str, label: Message, open: bool| {
                let view = cx.entity();
                action_button(id)
                    .icon(if open { "expand-all" } else { "collapse-all" })
                    .variant(ButtonVariant::Toolbar)
                    .tooltip(tooltip_card(say(label, cx)))
                    .on_press(move |_, cx| {
                        view.update(cx, |view, cx| view.open_all_documents(open, cx));
                    })
            };
            strip = strip
                .child(all(
                    "console-expand-all",
                    common::ACTION_EXPAND_ALL_LABEL,
                    true,
                ))
                .child(all(
                    "console-collapse-all",
                    common::ACTION_COLLAPSE_ALL_LABEL,
                    false,
                ));
        }
        let truncated = self.run.results.active().and_then(|r| r.page.cut_at());
        let truncated = truncated.map(|count| {
            let body = say_with(
                studio::CONSOLE_RESULT_TRUNCATED_BODY,
                &[("count", Arg::from(count as i64))],
                cx,
            );
            let strip = alert(AlertVariant::Warn).strip(true).child(text(body));
            mark("console-result-truncated", strip)
        });
        let plan = match self.run.results.active() {
            Some(ResultSet {
                seq,
                page: Body::Plan(plan),
            }) => Some((*seq, plan.clone())),
            _ => None,
        };
        let documents = self.docs().is_some();
        let keyed = self.kv_state().is_some();
        let shown = match plan {
            Some((seq, plan)) => self.plan_view(seq, &plan, cx),
            None if documents => self.document_result(cx),
            None if keyed => self.keyvalue_result(cx),
            None => {
                let grid = div().size_full().child(self.grid.clone());
                mark("console-result-grid", grid).into_any_element()
            }
        };
        let panel = div()
            .h(relative(0.6))
            .flex()
            .flex_col()
            .min_h_0()
            .children(self.stale_strip(cx))
            .child(mark("console-result-strip", strip))
            .children(find::bar(self, cx))
            .children(truncated)
            .child(div().flex_1().min_h_0().child(shown));
        mark("console-results", panel).into_any_element()
    }

    /// The shown results outlived their connection.
    fn stale_strip(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if Connections::shared(cx).read(cx).status(&self.connection_id) == "connected" {
            return None;
        }
        Some(view::stale_strip(
            "console-stale",
            "console-stale-reconnect",
            studio::COMMON_RECONNECT_LABEL,
            self.starting,
            Self::reconnect,
            cx,
        ))
    }

    fn snapshots(&self, rows: &[u64], columns: &[usize], cx: &App) -> Vec<RowSnapshot> {
        let source = self.grid.read(cx).source().clone();
        let names: Vec<&str> = columns
            .iter()
            .filter_map(|&c| Some(source.columns().get(c)?.key.as_ref()))
            .collect();
        let names = disambiguate_names(&names);
        let Some(page) = self.run.results.active().and_then(|r| r.page.table()) else {
            return Vec::new();
        };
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
    pub(super) fn cell_menu(
        &mut self,
        row: u64,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let grid = self.grid.read(cx);
        let selection = grid.selection().clone();
        let count = grid.source().columns().len();
        let rows = selection.rows(grid.source().row_count());
        let columns = selection.columns(count);
        if matches!(selection, Selection::Columns { .. }) {
            return self.column_menu(column, at, window, cx);
        }
        let single = rows.len() <= 1 && columns.len() <= 1;
        let (rows, columns) = if single {
            (vec![row], vec![column])
        } else {
            (rows, columns)
        };
        let picked = Rc::new(self.snapshots(&rows, &columns, cx));
        let of = |format: fn(&[RowSnapshot]) -> String| {
            let picked = picked.clone();
            move || format(&picked)
        };
        let items = if matches!(selection, Selection::Rows { .. }) {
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
        };
        open_menu(window, at, items, cx);
    }

    /// The whole shown column; the selection stays.
    pub(super) fn column_menu(
        &mut self,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = self.grid.read(cx).source().clone();
        let Some(name) = source.columns().get(column).map(|c| c.title.to_string()) else {
            return;
        };
        let rows: Vec<u64> = (0..source.row_count()).collect();
        let picked = self.snapshots(&rows, &[column], cx);
        let items = vec![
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
        ];
        open_menu(window, at, items, cx);
    }
}

//! The result strip over one grid, and what the grid copies.

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement as _, Pixels, Point, Styled as _, Window,
    div, relative,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_menu;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::connections::Connections;
use kira_studio::page::TabularPage;
use kira_studio::view_op::Status;
use kira_ui::column;
use kira_ui::controls::{AlertVariant, alert, tool_button};
use kira_ui::panel::{PartIds, StripSize, TabItem, TabStrip, tab_strip};
use kira_ui::scale::CONSOLE_RESULTS_SHARE;
use kira_ui::style::KiraStyle as _;
use kira_ui::{Space, row};
use kira_ui::{mark, text};

use super::ConsoleView;
use crate::console::run::{Body, ResultSet, Results};
use crate::doc_list::DocList as _;
use crate::find;
use crate::result_grid;
use crate::view::{self, say, say_with};

impl ConsoleView {
    fn close_results(&mut self, close: impl FnOnce(&mut Results<Body>), cx: &mut Context<Self>) {
        close(&mut self.run.results);
        self.show_active(cx);
    }

    fn result_menu(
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
            let entry = Entry::plain(id, say(label, cx)).disabled(disabled);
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

    fn tab_items(&self, shown: Option<u64>, cx: &Context<Self>) -> Vec<TabItem> {
        self.run
            .results
            .items()
            .iter()
            .enumerate()
            .map(|(at, result)| {
                let label = say_with(
                    studio::CONSOLE_RESULT_TAB_LABEL,
                    &[("n", Arg::from(at as i64 + 1))],
                    cx,
                );
                let glyph = if matches!(result.page, Body::Plan(_)) {
                    "list-tree"
                } else if result.page.documents().is_some() {
                    "json"
                } else if matches!(result.page, Body::KeyValue(_)) {
                    "symbol-key"
                } else {
                    "table"
                };
                TabItem::new(result.seq.to_string(), label)
                    .icon(glyph)
                    .active(Some(result.seq) == shown)
            })
            .collect()
    }

    fn result_strip(&self, actions: Div, shown: Option<u64>, cx: &mut Context<Self>) -> TabStrip {
        let (select, close, menu) = (cx.entity(), cx.entity(), cx.entity());
        tab_strip("console-result-strip", self.tab_items(shown, cx))
            .size(StripSize::Compact)
            .part_ids(PartIds {
                tab: "console-result-tab",
                activate: "console-result-name",
                close: "console-result-close",
            })
            .on_activate(move |id, _, cx| {
                if let Ok(seq) = id.parse() {
                    select.update(cx, |view, cx| {
                        view.run.results.select(seq);
                        view.show_active(cx);
                    });
                }
            })
            .on_close(move |id, _, cx| {
                if let Ok(seq) = id.parse() {
                    close.update(cx, |view, cx| {
                        view.close_results(|results| results.close(seq), cx);
                    });
                }
            })
            .on_context_menu(move |id, at, window, cx| {
                if let Ok(seq) = id.parse() {
                    menu.update(cx, |view, cx| view.result_menu(seq, at, window, cx));
                }
            })
            .actions(actions)
    }

    pub(super) fn results(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.run.results.active().map(|r| r.seq);
        let count = self.run.results.items().len();
        let mut actions = row(Space::S1).flex_none().ml_auto().pad_x(Space::S4);
        let status = match self.run.status() {
            Status::Loading => Some(say(common::STATE_RUNNING_STATUS, cx).to_string()),
            Status::Cancelled => Some(say(common::CANCELLED_STATUS, cx).to_string()),
            Status::Idle => Some(say_with(
                studio::CONSOLE_STATUS_RESULTS_STATUS,
                &[("count", Arg::from(count as i64))],
                cx,
            )),
            Status::Error => None,
        };
        if let Some(status) = status {
            actions = actions.child(mark("console-status", div().child(text(status))));
        }
        if self.docs().is_some() {
            let all = |id: &'static str, label: Message, open: bool| {
                let view = cx.entity();
                let glyph = if open { "expand-all" } else { "collapse-all" };
                tool_button(id, glyph, say(label, cx)).on_press(move |_, cx| {
                    view.update(cx, |view, cx| view.open_all_documents(open, cx));
                })
            };
            actions = actions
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
        let strip = self.result_strip(actions, active, cx);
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
                let grid = result_grid::framed(&self.grid);
                mark("console-result-grid", grid).into_any_element()
            }
        };
        let panel = column(Space::S0)
            .flex_1()
            .flex_basis(relative(CONSOLE_RESULTS_SHARE))
            .min_h_0()
            .children(self.stale_strip(cx))
            .child(strip)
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

    fn shown_table(&self) -> Option<&TabularPage> {
        self.run
            .results
            .active()
            .and_then(|r| r.page.table())
            .map(|table| &**table)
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
        let Some(table) = self.shown_table() else {
            return;
        };
        let items = result_grid::cell_items(&self.grid, table, row, column, cx);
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
        let Some(table) = self.shown_table() else {
            return;
        };
        let Some(items) = result_grid::column_items(&self.grid, table, column, cx) else {
            return;
        };
        open_menu(window, at, items, cx);
    }
}

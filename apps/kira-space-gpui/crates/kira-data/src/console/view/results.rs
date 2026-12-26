//! The result strip over one grid, and what the grid copies.

use std::rc::Rc;

use gpui::SharedString;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, StatefulInteractiveElement as _, Styled as _, Window, div, relative,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_menu;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::connections::Connections;
use kira_studio::page::TabularPage;
use kira_studio::view_op::Status;
use kira_ui::IconSize;
use kira_ui::column;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, tool_button,
};
use kira_ui::controls::{MenuAt, Press, RowMenu as _, focus_for};
use kira_ui::list::{RowLook, list_row};
use kira_ui::scale::CONSOLE_RESULTS_SHARE;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::colours;
use kira_ui::{Height, Space, Width, row};
use kira_ui::{icon, mark, text};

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

    fn chip(
        &self,
        at: usize,
        seq: u64,
        shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        let select = view.clone();
        let label = say_with(
            studio::CONSOLE_RESULT_TAB_LABEL,
            &[("n", Arg::from(at as i64 + 1))],
            cx,
        );
        // Inline: the chip is no taller than its close glyph needs.
        let close = action_button("console-result-close")
            .icon("close")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Inline)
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
        let glyph = if planned {
            "list-tree"
        } else if listed {
            "json"
        } else if keyed {
            "symbol-key"
        } else {
            "table"
        };
        let id = SharedString::from(format!("console-result:{seq}"));
        let stop = focus_for(&id, window, cx);
        let press: Press = Rc::new(move |_, cx| {
            select.update(cx, |view, cx| {
                view.run.results.select(seq);
                view.show_active(cx);
            });
        });
        let name = list_row("console-result-name", label)
            .focus_key(id)
            .focus_handle(&stop)
            .look(RowLook {
                gap: Some(Space::S2),
                ring: true,
                plain_cursor: true,
                hug: true,
                ..RowLook::default()
            })
            .inset(Space::S0)
            .leading(icon(glyph).sized(IconSize::Sm))
            .on_press(move |window, cx| press(window, cx));
        let chip = row(Space::S2)
            .tall(Height::ControlLg)
            .max_wide(Width::W36)
            .pad_x(Space::S3)
            .radius_sm()
            .map(|el| {
                if shown {
                    el.bg(colours::BG_ELEVATED.hsla())
                } else {
                    el.text_color(colours::FG_MUTED.hsla())
                        .hover(|el| el.bg(colours::BG_INPUT.hsla()))
                }
            })
            .child(name)
            .child(close);
        let chip = mark("console-result-tab", chip).data("active", shown.to_string());
        let chip = if shown {
            chip.data("class", "is-active")
        } else {
            chip
        };
        let (middle, menu) = (cx.entity(), cx.entity());
        let open: MenuAt = Rc::new(move |at, window, cx| {
            menu.update(cx, |view, cx| view.chip_menu(seq, at, window, cx));
        });
        div()
            .id(("console-result-chip", seq))
            .flex_none()
            .on_mouse_down(MouseButton::Middle, move |_, _, cx| {
                middle.update(cx, |view, cx| {
                    view.close_results(|results| results.close(seq), cx);
                });
            })
            .row_menu(&stop, open)
            .child(chip)
            .into_any_element()
    }

    pub(super) fn results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let active = self.run.results.active().map(|r| r.seq);
        let items: Vec<u64> = self.run.results.items().iter().map(|r| r.seq).collect();
        let mut strip = row(Space::S1)
            .id("console-result-strip")
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .min_w_0()
            .overflow_x_scroll();
        for (at, &seq) in items.iter().enumerate() {
            strip = strip.child(self.chip(at, seq, Some(seq) == active, window, cx));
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
                let glyph = if open { "expand-all" } else { "collapse-all" };
                tool_button(id, glyph, say(label, cx)).on_press(move |_, cx| {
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
                let grid = result_grid::framed(&self.grid);
                mark("console-result-grid", grid).into_any_element()
            }
        };
        let panel = column(Space::S0)
            .flex_1()
            .flex_basis(relative(CONSOLE_RESULTS_SHARE))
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

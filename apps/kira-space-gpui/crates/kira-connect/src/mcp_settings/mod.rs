//! Settings > Studio MCP: the server and what an agent may reach through it.

mod connections;
mod exec;
mod exec_rules;
mod rule_dialog;
mod scripts;
mod server;

use std::rc::Rc;

use gpui::{App, AppContext as _, ParentElement as _, Styled as _, div, px};
use kira_core::slices::SettingsPane;
use kira_ui::mark::text;
use kira_ui::tokens::{colours, lengths};

pub(crate) fn panes() -> Vec<SettingsPane> {
    vec![
        SettingsPane {
            section: "Studio MCP",
            order: 0,
            view: Rc::new(|_, _, cx| cx.new(server::ServerPane::new).into()),
        },
        SettingsPane {
            section: "Studio MCP connections",
            order: 0,
            view: Rc::new(|_, _, cx| cx.new(connections::ConnectionsPane::new).into()),
        },
        SettingsPane {
            section: "Studio MCP exec",
            order: 0,
            view: Rc::new(|_, window, cx| cx.new(|cx| exec::ExecPane::new(window, cx)).into()),
        },
        SettingsPane {
            section: "Studio MCP scripts",
            order: 0,
            view: Rc::new(|_, _, cx: &mut App| cx.new(scripts::ScriptsPane::new).into()),
        },
    ]
}

/// A pane's column of blocks.
fn column() -> gpui::Div {
    div().flex().flex_col().gap(px(lengths::S_2)).min_w_0()
}

fn muted(value: String) -> gpui::Div {
    div()
        .min_w_0()
        .text_color(colours::FG_MUTED.hsla())
        .child(text(value))
}

/// One exposure row: what it is at the left, its state and controls at the right.
fn row(words: gpui::Div, controls: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(lengths::S_2))
        .py(px(lengths::S_1))
        .child(words.flex_1().min_w_0())
        .child(
            controls
                .flex()
                .flex_none()
                .items_center()
                .gap(px(lengths::S_2)),
        )
}

//! Settings > Studio MCP: the server and what an agent may reach through it.

mod connections;
mod exec;
mod exec_rules;
mod rule_dialog;
mod scripts;
mod server;

use kira_ui::KiraStyle as _;
use kira_ui::Space;
use std::rc::Rc;

use gpui::{App, AppContext as _, ParentElement as _, Styled as _, div};
use kira_core::slices::SettingsPane;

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

/// One exposure row: what it is at the left, its state and controls at the right.
fn row(words: gpui::Div, controls: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_by(Space::S2)
        .pad_y(Space::S1)
        .child(words.flex_1().min_w_0())
        .child(controls.flex().flex_none().items_center().gap_by(Space::S2))
}

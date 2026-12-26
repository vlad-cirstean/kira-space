//! The Refresh button: one icon and one word wherever a view reads again.

use gpui::{App, SharedString};
use kira_i18n::messages::catalog::common;
use kira_ui::controls::{ActionButton, ButtonVariant, action_button, tool_button};
use kira_ui::overlay::tooltip_card;

use crate::shortcuts::{ShortcutId, chord};
use crate::text::t;

/// The icon Refresh button of a toolbar.
pub fn refresh_button(id: impl Into<SharedString>, cx: &App) -> ActionButton {
    tool_button(id, "refresh", t(cx, common::ACTION_REFRESH_LABEL, &[]))
}

/// [`refresh_button`] of the view the refresh chord reaches, with the chord on the tooltip.
pub fn view_refresh_button(id: impl Into<SharedString>, cx: &App) -> ActionButton {
    let label = t(cx, common::ACTION_REFRESH_LABEL, &[]);
    refresh_button(id, cx).tooltip(tooltip_card(label).shortcut(chord(ShortcutId::ViewRefresh, cx)))
}

/// The labelled Refresh button of a header or form bar.
pub fn refresh_action(id: impl Into<SharedString>, cx: &App) -> ActionButton {
    action_button(id)
        .icon("refresh")
        .label(t(cx, common::ACTION_REFRESH_LABEL, &[]))
        .variant(ButtonVariant::Toolbar)
}

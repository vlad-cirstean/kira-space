//! The past values of one variable, masked for a secret. Read only: an edit reverts.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Point,
    Styled as _, Window, div, px,
};
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client;
use kira_query::error::error_text;
use kira_studio::environments::matrix::history_at;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::point_popover;
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{self, VariablesHistoryArgs};
use kira_wire::model::VariableHistoryEntry;

use super::cells::MASK;
use super::reveal::{self, Key, Revealer as _};
use super::view::EnvironmentsView;

pub(super) struct History {
    at: Point<Pixels>,
    entries: Vec<(VariableHistoryEntry, Entity<RelativeTime>)>,
}

impl EnvironmentsView {
    pub(super) fn open_history(
        &mut self,
        owner_id: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(variable_id) = self
            .matrix(cx)
            .variable(owner_id, name)
            .map(|v| v.id.clone())
        else {
            return;
        };
        let at = window.mouse_position();
        self.revealed.forget_history();
        let call = client::call(
            bridge::VARIABLES_SERVICE_HISTORY,
            (VariablesHistoryArgs { variable_id },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(entries) => {
                        let entries = entries
                            .into_iter()
                            .map(|e| {
                                let at = history_at(&e.recorded_at);
                                (e, cx.new(|cx| RelativeTime::new(at, cx)))
                            })
                            .collect();
                        this.history = Some(History { at, entries });
                    }
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_history(&mut self, cx: &mut Context<Self>) {
        self.history = None;
        self.revealed().forget_history();
        cx.notify();
    }

    pub(super) fn history_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let history = self.history.as_ref()?;
        let close = cx.entity();
        let mut popover = point_popover("variable-history", history.at)
            .on_close(move |_, cx| close.update(cx, |this, cx| this.close_history(cx)));
        if history.entries.is_empty() {
            popover = popover.child(mark(
                "variable-history-empty",
                text(t(cx, workbench::ENVIRONMENTS_VARIABLE_HISTORY_EMPTY, &[])),
            ));
        }
        for (entry, when) in &history.entries {
            let key = Key::History(entry.id.clone());
            let visible = !entry.is_secret || self.revealed.is_visible(&key);
            let value = if entry.is_secret {
                self.revealed.get(&key).filter(|_| visible)
            } else {
                Some(entry.value.as_str())
            };
            let shown = match value {
                Some(value) => mark("variable-history-value", text(value.to_owned())),
                None => mark("variable-history-masked", text(MASK)),
            };
            let mut row = div().flex().items_center().gap(px(lengths::S_2)).child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_color(colours::FG_SUBTLE.hsla())
                            .child(when.clone()),
                    )
                    .child(div().truncate().child(shown)),
            );
            if entry.is_secret {
                let view = cx.entity();
                row = row.child(
                    action_button("variable-history-reveal")
                        .icon(if visible { "eye-closed" } else { "eye" })
                        .label(t(cx, common::ACTION_SHOW_LABEL, &[]))
                        .pressed(visible)
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::KiraIcon)
                        .on_press(move |window, cx| {
                            view.update(cx, |this, cx| {
                                if !this.revealed.toggle(&key) {
                                    reveal::reveal(key.clone(), false, window, cx);
                                }
                                cx.notify();
                            });
                        }),
                );
            }
            popover = popover.child(mark("variable-history-entry", row));
        }
        Some(popover.into_any_element())
    }
}

//! The past values of one variable, masked for a secret. Read only: an edit reverts.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Point,
    Styled as _, Window, div,
};
use kira_core::text::t;
use kira_core::view::relative::RelativeTime;
use kira_i18n::messages::catalog::workbench;
use kira_query::client;
use kira_query::error::error_text;
use kira_studio::environments::matrix::history_at;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::Tone;
use kira_ui::controls::toned_box;
use kira_ui::controls::{InlineKind, inline_state};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::point_popover;
use kira_ui::row;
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
        self.history = None;
        self.history_asked += 1;
        let asked = self.history_asked;
        let call = client::call(
            bridge::VARIABLES_SERVICE_HISTORY,
            (VariablesHistoryArgs { variable_id },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if this.history_asked != asked {
                    return;
                }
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
        self.history_asked += 1;
        self.revealed().forget_history();
        cx.notify();
    }

    pub(super) fn history_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let history = self.history.as_ref()?;
        let close = cx.entity();
        let mut popover = point_popover("variable-history", history.at)
            .on_close(move |_, cx| close.update(cx, |this, cx| this.close_history(cx)));
        if history.entries.is_empty() {
            popover = popover.child(
                inline_state(InlineKind::Empty)
                    .marked("variable-history-empty")
                    .child(text(t(
                        cx,
                        workbench::ENVIRONMENTS_VARIABLE_HISTORY_EMPTY,
                        &[],
                    ))),
            );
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
            let mut row = row(Space::S2).child(
                column(Space::S0)
                    .flex_1()
                    .min_w_0()
                    .child(toned_box(Tone::Muted, when.clone()))
                    .child(div().truncate().child(shown)),
            );
            if entry.is_secret {
                let view = cx.entity();
                row = row.child(reveal::eye_button(
                    "variable-history-reveal",
                    key,
                    visible,
                    view,
                    cx,
                ));
            }
            popover = popover.child(mark("variable-history-entry", row));
        }
        Some(popover.into_any_element())
    }
}

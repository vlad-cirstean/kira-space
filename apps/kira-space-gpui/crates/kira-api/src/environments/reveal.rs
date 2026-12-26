//! What the API pane reveals: a variable or one entry of its history, and the eye that asks.

use kira_ui::controls::tool_button;

use gpui::{App, Entity, SharedString};
use kira_core::dialogs::confirm::Question;
use kira_core::text::t;
use kira_core::view::reveal::{Ask, Reply, Reveals, reply, reveal};
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client;
use kira_ui::controls::ActionButton;
use kira_wire::bridge::{
    VARIABLES_SERVICE_REVEAL, VARIABLES_SERVICE_REVEAL_HISTORY, VariablesRevealArgs,
    VariablesRevealHistoryArgs,
};

/// What a reveal reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Variable(String),
    History(String),
}

impl Key {
    fn call(&self, confirmed: bool, cx: &App) -> Reply {
        match self {
            Self::Variable(id) => reply(
                client::call(
                    VARIABLES_SERVICE_REVEAL,
                    (VariablesRevealArgs {
                        variable_id: id.clone(),
                        confirmed,
                    },),
                    cx,
                ),
                cx,
            ),
            Self::History(id) => reply(
                client::call(
                    VARIABLES_SERVICE_REVEAL_HISTORY,
                    (VariablesRevealHistoryArgs {
                        history_id: id.clone(),
                        confirmed,
                    },),
                    cx,
                ),
                cx,
            ),
        }
    }

    pub(crate) fn ask(&self, cx: &App) -> Ask {
        let body = match self {
            Self::Variable(_) => workbench::ENVIRONMENTS_REVEAL_VARIABLE_BODY,
            Self::History(_) => workbench::ENVIRONMENTS_REVEAL_HISTORY_BODY,
        };
        let question = Question::plain(
            t(cx, workbench::ENVIRONMENTS_REVEAL_REVEAL_CONFIRM_TITLE, &[]),
            t(cx, body, &[]),
            t(cx, common::ACTION_SHOW_LABEL, &[]),
        );
        let failed = t(cx, workbench::ENVIRONMENTS_REVEAL_FAILED_ERROR, &[]);
        let key = self.clone();
        Ask::new(question, failed, move |confirmed, cx| {
            key.call(confirmed, cx)
        })
    }
}

/// The eye of a value the backend can show.
pub(crate) fn eye_button<V: Reveals<Key = Key>>(
    testid: impl Into<SharedString>,
    key: Key,
    visible: bool,
    view: Entity<V>,
    cx: &App,
) -> ActionButton {
    tool_button(
        testid,
        if visible { "eye-closed" } else { "eye" },
        t(cx, common::ACTION_SHOW_LABEL, &[]),
    )
    .pressed(visible)
    .on_press(move |window, cx| {
        view.update(cx, |this, cx| {
            if !this.revealed().toggle_mask(&key) {
                reveal(this, key.clone(), window, cx);
            }
            cx.notify();
        });
    })
}

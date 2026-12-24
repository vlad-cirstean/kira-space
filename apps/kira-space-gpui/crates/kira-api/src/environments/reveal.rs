//! Revealed secrets of one view. A value stays for a grace period, never in a query cache.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{App, Context, Entity, SharedString, Task, Window};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::work::git_credential::Secret;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::{self, Call};
use kira_query::error::error_text;
use kira_ui::controls::{ActionButton, ButtonSize, ButtonVariant, action_button};
use kira_wire::bridge::{
    VARIABLES_SERVICE_REVEAL, VARIABLES_SERVICE_REVEAL_HISTORY, VariablesRevealArgs,
    VariablesRevealHistoryArgs,
};
use kira_wire::environments::RevealResult;

const GRACE: Duration = Duration::from_secs(5 * 60);

/// What a reveal reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Variable(String),
    History(String),
}

impl Key {
    fn call(&self, confirmed: bool, cx: &App) -> Call<RevealResult> {
        match self {
            Self::Variable(id) => client::call(
                VARIABLES_SERVICE_REVEAL,
                (VariablesRevealArgs {
                    variable_id: id.clone(),
                    confirmed,
                },),
                cx,
            ),
            Self::History(id) => client::call(
                VARIABLES_SERVICE_REVEAL_HISTORY,
                (VariablesRevealHistoryArgs {
                    history_id: id.clone(),
                    confirmed,
                },),
                cx,
            ),
        }
    }
}

struct Shown {
    value: Secret,
    _expiry: Task<()>,
}

#[derive(Default)]
pub(crate) struct Revealed {
    shown: HashMap<Key, Shown>,
    /// Revealed, then hidden again: a second look needs no new gate.
    masked: HashSet<Key>,
}

impl Revealed {
    pub(crate) fn get(&self, key: &Key) -> Option<&str> {
        self.shown.get(key).map(|s| s.value.expose())
    }

    pub(crate) fn is_visible(&self, key: &Key) -> bool {
        self.shown.contains_key(key) && !self.masked.contains(key)
    }

    /// Flips an already revealed value; `false` when the gate is still ahead.
    pub(crate) fn toggle(&mut self, key: &Key) -> bool {
        if !self.shown.contains_key(key) {
            return false;
        }
        if !self.masked.remove(key) {
            self.masked.insert(key.clone());
        }
        true
    }

    pub(crate) fn forget_history(&mut self) {
        self.shown.retain(|k, _| !matches!(k, Key::History(_)));
        self.masked.retain(|k| !matches!(k, Key::History(_)));
    }
}

/// A view that reveals: it keeps the values and shows failures.
pub(crate) trait Revealer: Sized + 'static {
    fn revealed(&mut self) -> &mut Revealed;
    fn reveal_failed(&mut self, message: String);
}

fn keep<V: Revealer>(view: &mut V, key: Key, value: String, cx: &mut Context<V>) {
    let mut secret = Secret::default();
    secret.set(value);
    let expired = key.clone();
    let expiry = cx.spawn(async move |this, cx| {
        cx.background_executor().timer(GRACE).await;
        this.update(cx, |view: &mut V, cx| {
            view.revealed().shown.remove(&expired);
            cx.notify();
        })
        .ok();
    });
    view.revealed().masked.remove(&key);
    view.revealed().shown.insert(
        key,
        Shown {
            value: secret,
            _expiry: expiry,
        },
    );
}

/// The eye of a value the backend can show.
pub(crate) fn eye_button<V: Revealer>(
    testid: impl Into<SharedString>,
    key: Key,
    visible: bool,
    view: Entity<V>,
    cx: &App,
) -> ActionButton {
    action_button(testid)
        .icon(if visible { "eye-closed" } else { "eye" })
        .label(t(cx, common::ACTION_SHOW_LABEL, &[]))
        .pressed(visible)
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
        .on_press(move |window, cx| {
            view.update(cx, |this, cx| {
                if !this.revealed().toggle(&key) {
                    reveal(key.clone(), false, window, cx);
                }
                cx.notify();
            });
        })
}

/// Runs the reveal gate: a plain answer shows, a confirmation request asks first.
pub(crate) fn reveal<V: Revealer>(
    key: Key,
    confirmed: bool,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let call = key.call(confirmed, cx);
    cx.spawn_in(window, async move |this, cx| {
        let answer = call.wait().await;
        this.update_in(cx, |view, window, cx| {
            match answer {
                Ok(result) => match result.outcome.as_str() {
                    "revealed" => keep(view, key, result.value.unwrap_or_default(), cx),
                    "cancelled" => {}
                    "confirmation-required" if !confirmed => ask(key, window, cx),
                    _ => {
                        let message = result.error.unwrap_or_else(|| {
                            t(cx, workbench::ENVIRONMENTS_REVEAL_FAILED_ERROR, &[])
                        });
                        view.reveal_failed(message);
                    }
                },
                Err(error) => view.reveal_failed(error_text(&error)),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

fn ask<V: Revealer>(key: Key, window: &mut Window, cx: &mut Context<V>) {
    let Some(dialog) =
        OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm)
    else {
        return;
    };
    let body = match key {
        Key::Variable(_) => workbench::ENVIRONMENTS_REVEAL_VARIABLE_BODY,
        Key::History(_) => workbench::ENVIRONMENTS_REVEAL_HISTORY_BODY,
    };
    let question = Question {
        title: t(cx, workbench::ENVIRONMENTS_REVEAL_REVEAL_CONFIRM_TITLE, &[]),
        message: t(cx, body, &[]),
        confirm_label: t(cx, common::ACTION_SHOW_LABEL, &[]),
        tone: Tone::Primary,
        secondary_label: String::new(),
        run: None,
    };
    let weak = cx.weak_entity();
    let handle = window.window_handle();
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice != Choice::Confirm {
                    return;
                }
                handle
                    .update(cx, |_, window, cx| {
                        weak.update(cx, |_, cx| reveal(key, true, window, cx)).ok();
                    })
                    .ok();
            },
            cx,
        );
    });
}

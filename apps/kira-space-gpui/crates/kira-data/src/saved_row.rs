//! One saved query of a list: apply it, pin it, rename or delete it.

use gpui::{AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, Window};
use gpui_component::input::InputState;
use kira_core::behaviour::action::is_conflict;
use kira_core::dialogs::confirm::Question;
use kira_core::view::confirm::ask_either;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_ui::controls::{ButtonVariant, Tone, action_button};
use kira_ui::list::{list_row, row_action};
use kira_ui::overlay::TextPrompt;
use kira_wire::bridge::{
    QUERIES_SERVICE_DELETE, QUERIES_SERVICE_TOUCH, QUERIES_SERVICE_UPDATE, QueriesIdArgs,
};
use kira_wire::model::SavedQuery;
use kira_wire::{Json, Method};
use serde_json::json;

use crate::paged::RowStop;
use crate::view::{save_prompt, say};

/// What the name prompt is for.
pub(crate) enum Naming {
    /// The applied query or typed text, not yet saved.
    Current,
    Saved(Box<SavedQuery>),
}

/// The open name prompt of a saved list.
pub(crate) struct NamePrompt {
    of: Naming,
    input: Entity<InputState>,
}

impl NamePrompt {
    /// Holds a saved entry's name, and takes the focus.
    pub(crate) fn open(of: Naming, window: &mut Window, cx: &mut App) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| {
            if let Naming::Saved(entry) = &of {
                input.set_value(entry.name.clone(), window, cx);
            }
            input.focus(window, cx);
        });
        Self { of, input }
    }

    /// The prompt, titled for a new name or for a rename.
    pub(crate) fn draw(&self, current: Message, rename: Message, cx: &App) -> TextPrompt {
        let title = match self.of {
            Naming::Current => current,
            Naming::Saved(_) => rename,
        };
        save_prompt(title, &self.input, cx)
    }

    /// What was named, trimmed; `None` for an empty name.
    pub(crate) fn submitted(self, cx: &App) -> Option<(Naming, String)> {
        let name = self.input.read(cx).value().trim().to_owned();
        (!name.is_empty()).then_some((self.of, name))
    }
}

/// Moves an applied entry up the list. Only the order rides on it, so a failure is dropped.
pub(crate) fn touch_saved(id: String, cx: &mut App) {
    let call = client::call(QUERIES_SERVICE_TOUCH, (QueriesIdArgs { id },), cx);
    cx.spawn(async move |_| call.wait().await.ok()).detach();
}

pub(crate) fn delete_saved(
    id: String,
    cx: &App,
) -> impl Future<Output = Result<(), CallError>> + 'static {
    client::call(QUERIES_SERVICE_DELETE, (QueriesIdArgs { id },), cx).wait()
}

/// What a press of one row does, in the view that holds the list.
pub(crate) type Act<V> = fn(&mut V, SavedQuery, &mut Window, &mut Context<V>);

pub(crate) struct Acts<V> {
    pub apply: Act<V>,
    pub pin: Act<V>,
    /// `None`: entries have no name to change.
    pub rename: Option<Act<V>>,
    pub delete: Act<V>,
}

/// The row marked `testid`; `at` tells its controls apart. `stop` gives it a focus of its own.
pub(crate) fn saved_row<V: 'static>(
    testid: &'static str,
    at: usize,
    entry: &SavedQuery,
    acts: Acts<V>,
    stop: Option<RowStop>,
    cx: &mut Context<V>,
) -> AnyElement {
    let press = |act: Act<V>| {
        let (view, entry) = (cx.entity(), entry.clone());
        move |window: &mut Window, cx: &mut gpui::App| {
            let entry = entry.clone();
            view.update(cx, |view, cx| act(view, entry, window, cx));
        }
    };
    let apply = press(acts.apply);
    let listed = stop.is_some();
    let tool = |id: &str, icon: &'static str, label, act: Act<V>| {
        action_button(id.to_owned())
            .icon(icon)
            .name(label)
            .variant(ButtonVariant::Toolbar)
            .on_press(press(act))
    };
    let star = if entry.pinned {
        "star-full"
    } else {
        "star-empty"
    };
    let pin_tone = if entry.pinned {
        Tone::Warn
    } else {
        Tone::Muted
    };
    let pin = tool(
        "saved-entry-pin",
        star,
        say(studio::SAVED_LIST_PIN_TOOLTIP, cx),
        acts.pin,
    )
    .tone(pin_tone);
    let mut row = list_row(testid, entry.name.clone())
        .focus_key(format!("{testid}:{at}"))
        .leading(row_action(pin))
        .on_press(move |window, cx| {
            // The list's row would take the focus the applied query was given.
            if listed {
                cx.stop_propagation();
            }
            apply(window, cx);
        });
    if let Some(rename) = acts.rename {
        let label = say(common::ACTION_RENAME_LABEL, cx);
        row = row.action(tool("saved-entry-rename", "edit", label, rename));
    }
    let label = say(common::ACTION_DELETE_LABEL, cx);
    row = row.action(tool("saved-entry-delete", "trash", label, acts.delete));
    if let Some(stop) = stop {
        row = row
            .focus_handle(&stop.focus)
            .data("tabindex", if stop.stop { "0" } else { "-1" });
    }
    row.into_any_element()
}

/// The web sends an update's absent fields as `null`; the generated argument type omits them.
const UPDATE: Method<(Json,), SavedQuery> = Method::new(QUERIES_SERVICE_UPDATE.name());

/// What became of a guarded write of a saved entry.
pub(crate) enum Guarded {
    /// The overwrite question is open; one of the others follows.
    Asking,
    Written,
    Declined,
    Failed(String),
}

/// Writes `entry` as it was shown. One another window changed asks before overwriting.
pub(crate) fn update_saved<V: 'static>(
    entry: &SavedQuery,
    name: Option<String>,
    pinned: Option<bool>,
    window: &mut Window,
    cx: &mut Context<V>,
    report: fn(&mut V, Guarded, &mut Context<V>),
) {
    let guarded = json!({
        "id": entry.id,
        "name": name,
        "pinned": pinned,
        "expect": { "name": entry.name, "pinned": entry.pinned },
    });
    let mut plain = guarded.clone();
    plain["expect"] = Json::Null;
    let call = client::call(UPDATE, (guarded,), cx);
    let handle = window.window_handle();
    cx.spawn(async move |this, cx| {
        let reply = call.wait().await;
        this.update(cx, |view, cx| match reply {
            Ok(_) => report(view, Guarded::Written, cx),
            Err(error) if is_conflict(&error) => {
                let message = error_text(&error);
                let body = say(studio::COMMON_OVERWRITE_CONFIRM_BODY, cx);
                let question = Question::danger(
                    say(studio::COMMON_OVERWRITE_CONFIRM_TITLE, cx).to_string(),
                    format!("{message} {body}"),
                    say(common::ACTION_OVERWRITE_LABEL, cx).to_string(),
                );
                report(view, Guarded::Asking, cx);
                let view_handle = cx.entity().downgrade();
                let answer = move |agreed: bool, cx: &mut App| {
                    view_handle
                        .update(cx, |view, cx| {
                            if !agreed {
                                return report(view, Guarded::Declined, cx);
                            }
                            let call = client::call(UPDATE, (plain,), cx);
                            cx.spawn(async move |this, cx| {
                                let outcome = match call.wait().await {
                                    Ok(_) => Guarded::Written,
                                    Err(error) => Guarded::Failed(error_text(&error)),
                                };
                                this.update(cx, |view, cx| report(view, outcome, cx)).ok();
                            })
                            .detach();
                        })
                        .ok();
                };
                if !ask_either(question, handle.window_id(), cx, answer) {
                    report(view, Guarded::Failed(message), cx);
                }
            }
            Err(error) => report(view, Guarded::Failed(error_text(&error)), cx),
        })
        .ok();
    })
    .detach();
}

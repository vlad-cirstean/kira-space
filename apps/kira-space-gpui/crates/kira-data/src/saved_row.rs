//! One saved query of a list: apply it, pin it, rename or delete it.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_core::behaviour::action::is_conflict;
use kira_core::dialogs::confirm::{Choice, Question, Tone as AskTone};
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::Space;
use kira_ui::controls::{ButtonVariant, Tone, action_button};
use kira_ui::style::KiraStyle as _;
use kira_ui::{mark, text};
use kira_wire::bridge::QUERIES_SERVICE_UPDATE;
use kira_wire::model::SavedQuery;
use kira_wire::{Json, Method};
use serde_json::json;

use crate::paged::RowStop;
use crate::view::say;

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
    let label = div()
        .id(("saved-entry-label", at))
        .flex_1()
        .child(text(entry.name.clone()))
        .on_click(move |_, window, cx| {
            // The list's row would take the focus the applied query was given.
            if listed {
                cx.stop_propagation();
            }
            apply(window, cx);
        });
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
    let row = div()
        .id((testid, at))
        .when_some(stop.as_ref(), |el, stop| el.track_focus(&stop.focus))
        .flex()
        .items_center()
        .gap_by(Space::S2)
        .child(
            tool(
                "saved-entry-pin",
                star,
                say(studio::SAVED_LIST_PIN_TOOLTIP, cx),
                acts.pin,
            )
            .tone(pin_tone),
        )
        .child(label)
        .children(acts.rename.map(|rename| {
            let label = say(common::ACTION_RENAME_LABEL, cx);
            tool("saved-entry-rename", "edit", label, rename)
        }))
        .child(tool(
            "saved-entry-delete",
            "trash",
            say(common::ACTION_DELETE_LABEL, cx),
            acts.delete,
        ));
    let marked = mark(testid, row);
    let marked = match stop {
        Some(stop) => stop.mark(marked),
        None => marked,
    };
    marked.into_any_element()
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
                let Some(overlays) = OverlayRegistry::of(handle.window_id(), cx) else {
                    return report(view, Guarded::Failed(message), cx);
                };
                let body = say(studio::COMMON_OVERWRITE_CONFIRM_BODY, cx);
                let question = Question {
                    title: say(studio::COMMON_OVERWRITE_CONFIRM_TITLE, cx).to_string(),
                    message: format!("{message} {body}"),
                    confirm_label: say(common::ACTION_OVERWRITE_LABEL, cx).to_string(),
                    tone: AskTone::Danger,
                    secondary_label: String::new(),
                    run: None,
                };
                report(view, Guarded::Asking, cx);
                let view = cx.entity().downgrade();
                let answer = move |choice: Choice, cx: &mut App| {
                    view.update(cx, |view, cx| {
                        if choice != Choice::Confirm {
                            return report(view, Guarded::Declined, cx);
                        }
                        let call = client::call(UPDATE, (plain,), cx);
                        cx.spawn(async move |this, cx| {
                            let outcome = match call.wait().await {
                                Ok(_) => Guarded::Written,
                                Err(error) => Guarded::Failed(error.to_string()),
                            };
                            this.update(cx, |view, cx| report(view, outcome, cx)).ok();
                        })
                        .detach();
                    })
                    .ok();
                };
                overlays
                    .confirm
                    .update(cx, |dialog, cx| dialog.ask(question, answer, cx));
            }
            Err(error) => report(view, Guarded::Failed(error.to_string()), cx),
        })
        .ok();
    })
    .detach();
}

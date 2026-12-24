//! The `http-request` tab: its kind, and what the strip and the close question read from a view.

mod body;
mod compare;
mod dialogs;
mod edit_raw;
mod find;
mod history;
mod pane;
mod popover;
mod raw;
mod response;
mod send;
mod settings;
mod status;
mod tables;
mod variables;
mod view;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use gpui::{App, Context, Global, SharedString, Subscription, Task, WeakEntity, Window};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::tabs::{Redraw, TabBadge, TabIcon, TabKind};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::request::HttpState;
use kira_studio::api::url::split;
use kira_wire::Json;
use kira_wire::model::TabRecord;

pub(crate) use dialogs::{host_of, open_dynamic_values, open_import};
pub(crate) use view::HttpView;

use crate::tabs::HTTP;

/// What the strip, the close question and the saved tabs read about each request view.
#[derive(Default)]
struct Shared {
    views: HashMap<String, WeakEntity<HttpView>>,
    dirty: HashSet<String>,
    colours: HashMap<String, SharedString>,
    /// Ops in flight, cancelled when their tab closes.
    running: HashMap<String, String>,
}

impl Global for Shared {}

thread_local! {
    /// The private tabs. Not a global: `persisted` is told no context.
    static PRIVATE: RefCell<HashSet<String>> = RefCell::default();
}

fn is_private(tab_id: &str) -> bool {
    PRIVATE.with_borrow(|set| set.contains(tab_id))
}

fn set_private(tab_id: &str, private: bool) {
    PRIVATE.with_borrow_mut(|set| {
        if private {
            set.insert(tab_id.to_owned());
        } else {
            set.remove(tab_id);
        }
    });
}

/// Saves an unbound request under a name and place the person picks.
pub(super) fn open_save_as(
    view: &mut HttpView,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut Context<HttpView>,
) {
    let save = dialogs::SaveAs {
        state: view.state.clone(),
        name: view.title(cx),
        view: cx.weak_entity(),
        done,
    };
    let key = view.win_key.clone();
    // The close question's dialog is still closing: open after it.
    window.defer(cx, move |window, cx| {
        dialogs::open_save(&key, save, window, cx)
    });
}

/// The stored request changed since it was read: overwrite it or leave it.
pub(super) fn confirm_overwrite(
    view: WeakEntity<HttpView>,
    message: String,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(dialog) =
        OverlayRegistry::of(window.window_handle().window_id(), cx).map(|o| o.confirm)
    else {
        return;
    };
    let body = t(cx, studio::COMMON_OVERWRITE_CONFIRM_BODY, &[]);
    let question = Question {
        title: t(cx, studio::COMMON_OVERWRITE_CONFIRM_TITLE, &[]),
        message: join_sentences(&[&message, &body]),
        confirm_label: t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    let handle = window.window_handle();
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice != Choice::Confirm {
                    if let Some(done) = done {
                        done.try_send(false).ok();
                    }
                    return;
                }
                handle
                    .update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| view.write_saved(done, true, window, cx))
                            .ok();
                    })
                    .ok();
            },
            cx,
        );
    });
}

pub(crate) struct HttpKind;

fn state_of(stored: &Json) -> Option<HttpState> {
    let state: HttpState = serde_json::from_value(stored.clone()).ok()?;
    Some(state.settle())
}

fn json_of(state: &HttpState) -> Json {
    serde_json::to_value(state).unwrap_or_default()
}

/// The name, else the URL's path or host, else the text as typed.
pub(crate) fn title_of(name: &str, url_text: &str, cx: &App) -> String {
    if !name.is_empty() {
        return name.to_owned();
    }
    let trimmed = url_text.trim();
    if trimmed.is_empty() {
        return t(cx, studio::API_COMMON_NEW_REQUEST_LABEL, &[]);
    }
    let base = split(trimmed).0;
    let parsed = if base.contains("://") {
        url::Url::parse(base)
    } else {
        url::Url::parse(&format!("http://{base}"))
    };
    if let Ok(parsed) = parsed {
        if parsed.path().len() > 1 {
            return parsed.path().replace("%7B", "{").replace("%7D", "}");
        }
        if let Some(host) = parsed.host_str() {
            return match parsed.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            };
        }
    }
    trimmed.to_owned()
}

impl TabKind for HttpKind {
    fn kind(&self) -> &'static str {
        HTTP
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        state_of(&stored).map(|s| json_of(&s))
    }

    fn default_state(&self) -> Json {
        json_of(&HttpState::default())
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        let mut state = state_of(&tab.state).unwrap_or_default();
        state.item_id = None;
        json_of(&state)
    }

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString {
        let text = |key: &str| {
            tab.state
                .get(key)
                .and_then(Json::as_str)
                .unwrap_or_default()
        };
        title_of(text("name"), text("url"), cx).into()
    }

    fn icon(&self, _: &TabRecord, _: &App) -> TabIcon {
        TabIcon::Named("globe".into())
    }

    fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
        !is_private(tab_id)
            && cx
                .try_global::<Shared>()
                .is_some_and(|s| s.dirty.contains(tab_id))
    }

    fn has_close_question(&self) -> bool {
        true
    }

    fn confirm_close(&self, tab_id: &str, cx: &mut App) -> Option<Task<bool>> {
        let view = cx.try_global::<Shared>()?.views.get(tab_id)?.upgrade()?;
        let window = cx.active_window()?;
        let dialog = OverlayRegistry::of(window.window_id(), cx)?.confirm;
        let (name, bound) = view.update(cx, |view, cx| view.close_facts(cx));
        let body = if bound {
            studio::API_TAB_CLOSE_MODIFIED_BODY
        } else {
            studio::API_TAB_CLOSE_UNSAVED_BODY
        };
        let question = Question {
            title: t(cx, studio::API_TAB_CLOSE_TITLE, &[("name", name.into())]),
            message: t(cx, body, &[]),
            confirm_label: t(cx, common::ACTION_SAVE_LABEL, &[]),
            tone: Tone::Primary,
            secondary_label: t(cx, common::ACTION_DISCARD_LABEL, &[]),
            run: None,
        };
        let (answer, closed) = async_channel::bounded::<bool>(1);
        let weak = view.downgrade();
        dialog.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| match choice {
                    Choice::Secondary => {
                        answer.try_send(true).ok();
                    }
                    Choice::Confirm => {
                        weak.update(cx, |view, cx| view.save_then(Some(answer), cx))
                            .ok();
                    }
                    Choice::Cancel => {
                        answer.try_send(false).ok();
                    }
                },
                cx,
            );
        });
        Some(cx.spawn(async move |_| closed.recv().await.unwrap_or(false)))
    }

    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        set_private(tab_id, false);
        if !cx.has_global::<Shared>() {
            return;
        }
        let shared = cx.global_mut::<Shared>();
        shared.views.remove(tab_id);
        shared.dirty.remove(tab_id);
        shared.colours.remove(tab_id);
        if let Some(op) = shared.running.remove(tab_id) {
            kira_studio::data::cancel(&op, cx);
        }
    }

    fn module(&self) -> Option<&'static str> {
        Some("api")
    }

    fn persisted(&self, tab: &TabRecord) -> bool {
        !is_private(&tab.id)
    }

    fn incognito(&self, tab_id: &str, _: &App) -> bool {
        is_private(tab_id)
    }

    fn rail_colour(&self, tab: &TabRecord, cx: &App) -> Option<SharedString> {
        cx.try_global::<Shared>()?.colours.get(&tab.id).cloned()
    }

    fn watch(&self, redraw: Redraw, cx: &mut App) -> Vec<Subscription> {
        vec![cx.observe_global::<Shared>(move |cx| redraw(cx))]
    }

    fn badge(&self, tab: &TabRecord, cx: &App) -> Option<TabBadge> {
        is_private(&tab.id).then(|| TabBadge {
            icon: "eye-closed".into(),
            tooltip: t(cx, studio::API_COMMON_INCOGNITO_CHIP_TOOLTIP, &[]).into(),
        })
    }
}

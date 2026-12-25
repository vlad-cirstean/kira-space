//! What the HTTP and gRPC request tabs share: the tab kind, the environment a tab reads, the head
//! row, and the save flow.

mod ask;
mod chrome;
mod draft;
mod find;
mod history;
mod popover;
mod tab;
mod variables;

use kira_ui::overlay::DelayedTooltip as _;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement as _, ParentElement as _, SharedString, Styled as _, Subscription, Task,
    WeakEntity, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::tabs::store::{Discard, held_anywhere, save_holding};
use kira_core::tabs::{Redraw, TabBadge, TabIcon, TabKind};
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, CallError};
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_studio::api::request::HttpState;
use kira_ui::controls::BadgeVariant;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_wire::Json;
use kira_wire::bridge::{COLLECTIONS_SERVICE_LIST, CollectionsItemArgs};
use kira_wire::model::TabRecord;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub(crate) use chrome::{
    Frame, Head, RequestChrome, chip_box, picker_trigger, plain_bar, remove_button, tool_button,
};
pub(crate) use draft::Draft;
pub(crate) use find::{Find, FindHost, Side};
pub(crate) use history::{HistoryHost, HistoryIds, HistoryList, HistoryTexts, Recorded, Snapshot};
pub(crate) use popover::{VarPanel, VarPopover};
pub(crate) use tab::{RequestView, TabCore, later};
pub(crate) use variables::{BodySource, Extra, FieldSource, Scope as VarScope, SharedScope};

/// A button press that runs `run` on the view.
pub(crate) fn pressed<V: 'static>(
    view: WeakEntity<V>,
    run: fn(&mut V, &mut Window, &mut Context<V>),
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        view.update(cx, |view, cx| run(view, window, cx)).ok();
    }
}

/// A status chip: `tone` colours it, `meaning` is its tooltip.
pub(crate) fn tone_chip(
    testid: &'static str,
    tone: &'static str,
    label: String,
    meaning: String,
) -> AnyElement {
    let variant = match tone {
        "ok" => BadgeVariant::Ok,
        "info" => BadgeVariant::Info,
        "warn" => BadgeVariant::Warn,
        _ => BadgeVariant::Error,
    };
    let (fill, colour) = variant.colours();
    let chip = chip_box()
        .text_color(colour)
        .when_some(fill, |el, fill| el.bg(fill))
        .id(SharedString::from(format!("{testid}-chip")))
        .child(text(label))
        .delayed_tooltip(tooltip_of(tooltip_card(SharedString::from(meaning))));
    mark(testid, chip)
        .variant(variant.name())
        .data("tone", tone)
        .font_data()
        .into_any_element()
}

/// What the strip, the close question and the saved tabs read about each request view.
#[derive(Default)]
pub(crate) struct Shared {
    views: HashMap<String, Rc<dyn Closing>>,
    dirty: HashSet<String>,
    colours: HashMap<String, SharedString>,
    /// Ops in flight, cancelled when their tab closes.
    pub(crate) running: HashMap<String, String>,
}

impl Global for Shared {}

impl Shared {
    fn marked(&self, tab_id: &str, dirty: bool, colour: Option<&str>) -> bool {
        self.dirty.contains(tab_id) == dirty
            && self.colours.get(tab_id).map(SharedString::as_ref) == colour
    }

    fn mark(&mut self, tab_id: String, dirty: bool, colour: Option<String>) {
        if dirty {
            self.dirty.insert(tab_id.clone());
        } else {
            self.dirty.remove(&tab_id);
        }
        match colour {
            Some(c) => self.colours.insert(tab_id, c.into()),
            None => self.colours.remove(&tab_id),
        };
    }

    pub(crate) fn publish(tab_id: String, dirty: bool, colour: Option<String>, cx: &mut App) {
        let same = cx
            .try_global::<Shared>()
            .is_some_and(|s| s.marked(&tab_id, dirty, colour.as_deref()));
        if !same {
            cx.default_global::<Shared>().mark(tab_id, dirty, colour);
        }
    }

    pub(crate) fn watch_view<V: RequestView>(tab_id: &str, view: WeakEntity<V>, cx: &mut App) {
        cx.default_global::<Shared>()
            .views
            .insert(tab_id.to_owned(), Rc::new(view));
    }
}

pub(crate) trait Closing {
    fn alive(&self) -> bool;
    fn facts(&self, cx: &mut App) -> Option<(String, bool)>;
    fn save(&self, done: async_channel::Sender<bool>, cx: &mut App);
    fn toggle_incognito(&self, cx: &mut App);
}

impl<V: RequestView> Closing for WeakEntity<V> {
    fn alive(&self) -> bool {
        self.upgrade().is_some()
    }

    fn facts(&self, cx: &mut App) -> Option<(String, bool)> {
        self.update(cx, |view, cx| view.close_facts(cx)).ok()
    }

    fn save(&self, done: async_channel::Sender<bool>, cx: &mut App) {
        self.update(cx, |view, cx| view.save_then(Some(done), cx))
            .ok();
    }

    fn toggle_incognito(&self, cx: &mut App) {
        self.update(cx, |view, cx| view.toggle_incognito(cx)).ok();
    }
}

thread_local! {
    /// The private tabs. Not a global: `persisted` is told no context.
    static PRIVATE: RefCell<HashSet<String>> = RefCell::default();
}

pub(crate) fn is_private(tab_id: &str) -> bool {
    PRIVATE.with_borrow(|set| set.contains(tab_id))
}

pub(crate) fn set_private(tab_id: &str, private: bool) {
    PRIVATE.with_borrow_mut(|set| {
        if private {
            set.insert(tab_id.to_owned());
        } else {
            set.remove(tab_id);
        }
    });
}

/// The tab menu's incognito switch: a tab never shown has no view to do it.
fn toggle_from_menu(tab_id: &str, cx: &mut App) {
    let view = cx
        .try_global::<Shared>()
        .and_then(|shared| shared.views.get(tab_id))
        .filter(|view| view.alive())
        .cloned();
    match view {
        Some(view) => view.toggle_incognito(cx),
        None => {
            set_private(tab_id, !is_private(tab_id));
            // The mutable read is what redraws the strips.
            cx.default_global::<Shared>();
            save_holding(tab_id, cx);
        }
    }
}

/// The stored request changed since it was read: overwrite it or leave it.
pub(crate) fn confirm_overwrite<V: RequestView>(
    view: WeakEntity<V>,
    message: String,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut App,
) {
    let body = t(cx, studio::COMMON_OVERWRITE_CONFIRM_BODY, &[]);
    let question = ask::danger(
        t(cx, studio::COMMON_OVERWRITE_CONFIRM_TITLE, &[]),
        &[&message, &body],
        t(cx, common::ACTION_OVERWRITE_LABEL, &[]),
    );
    let handle = window.window_handle();
    let refused = done.clone();
    ask::confirm(
        question,
        move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| view.write_saved(done, true, window, cx))
                        .ok();
                })
                .ok();
        },
        move || {
            if let Some(done) = refused {
                done.try_send(false).ok();
            }
        },
        window,
        cx,
    );
}

/// Waits for a save: `stored` runs on success, a conflict asks, any other failure shows.
pub(crate) fn settle_write<V: RequestView, R: DeserializeOwned + 'static>(
    call: client::Call<R>,
    stored: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let handle = window.window_handle();
    cx.spawn(async move |this, cx| {
        let answer = call.wait().await;
        let ok = answer.is_ok();
        let refused = this.update(cx, |view, cx| match answer {
            Ok(_) => {
                stored(view, cx);
                view.clear_error();
                crate::save_error(view.win_key(), None, cx);
                client::invalidate(&Prefix::method(COLLECTIONS_SERVICE_LIST), cx);
                cx.notify();
                None
            }
            Err(error) => Some(error),
        });
        match refused {
            Ok(Some(CallError::Remote(error))) if error.code == "E_CONFLICT" => {
                handle
                    .update(cx, |_, window, cx| {
                        confirm_overwrite(this, error.message, done, window, cx);
                    })
                    .ok();
                return;
            }
            Ok(Some(error)) => {
                this.update(cx, |view, cx| {
                    crate::save_error(view.win_key(), Some(error_text(&error)), cx);
                })
                .ok();
            }
            _ => {}
        }
        if let Some(done) = done {
            done.send(ok).await.ok();
        }
    })
    .detach();
}

/// The stored state of one protocol's tab.
pub(crate) trait RequestDoc: Default + Serialize + DeserializeOwned + 'static {
    const KIND: &'static str;
    const ICON: &'static str;
    fn settle(self) -> Self {
        self
    }
    fn unbind(&mut self);
    fn title_of(state: &Json, cx: &App) -> String;
}

/// A text field of a stored state, `""` when absent.
pub(crate) fn text_of<'a>(state: &'a Json, key: &str) -> &'a str {
    state.get(key).and_then(Json::as_str).unwrap_or_default()
}

/// A filter input that redraws the view as it is typed in.
pub(crate) fn filter_input<V: 'static>(
    placeholder: Message,
    window: &mut Window,
    cx: &mut Context<V>,
) -> (Entity<InputState>, Subscription) {
    let filter = cx.new(|cx| InputState::new(window, cx).placeholder(t(cx, placeholder, &[])));
    let subscription = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    });
    (filter, subscription)
}

pub(crate) fn state_of<D: RequestDoc>(stored: &Json) -> Option<D> {
    let state: D = serde_json::from_value(stored.clone()).ok()?;
    Some(state.settle())
}

pub(crate) fn json_of<D: RequestDoc>(state: &D) -> Json {
    serde_json::to_value(state).unwrap_or_default()
}

fn viewed(tab_id: &str, cx: &App) -> bool {
    cx.try_global::<Shared>()
        .and_then(|s| s.views.get(tab_id))
        .is_some_and(|view| view.alive())
}

pub(crate) struct RequestKind<D>(pub(crate) PhantomData<D>);

impl<D: Draft> TabKind for RequestKind<D> {
    fn kind(&self) -> &'static str {
        D::KIND
    }

    fn parse(&self, stored: Json) -> Option<Json> {
        state_of::<D>(&stored).map(|s| json_of(&s))
    }

    fn default_state(&self) -> Json {
        json_of(&D::default())
    }

    fn duplicate(&self, tab: &TabRecord) -> Json {
        let mut state = state_of::<D>(&tab.state).unwrap_or_default();
        state.unbind();
        json_of(&state)
    }

    fn menu_extras(&self, tab: &TabRecord, cx: &App) -> Vec<MenuItem> {
        let label = if is_private(&tab.id) {
            studio::TABS_INCOGNITO_OFF_LABEL
        } else {
            studio::TABS_INCOGNITO_LABEL
        };
        let entry = Entry {
            id: "incognito".into(),
            label: t(cx, label, &[]).into(),
            icon: Some("eye-closed".into()),
            ..Entry::default()
        };
        let tab_id = tab.id.clone();
        vec![MenuItem::item(entry, move |cx| {
            toggle_from_menu(&tab_id, cx)
        })]
    }

    fn title(&self, tab: &TabRecord, cx: &App) -> SharedString {
        D::title_of(&tab.state, cx).into()
    }

    fn icon(&self, _: &TabRecord, _: &App) -> TabIcon {
        TabIcon::Named(D::ICON.into())
    }

    fn is_dirty(&self, tab_id: &str, cx: &App) -> bool {
        !is_private(tab_id)
            && cx
                .try_global::<Shared>()
                .is_some_and(|s| s.dirty.contains(tab_id))
    }

    // A tab not shown since start has no view to mark it: the record tells. A bound one counts as
    // dirty until its saved row is read.
    fn is_dirty_tab(&self, tab: &TabRecord, cx: &App) -> bool {
        if viewed(&tab.id, cx) {
            return self.is_dirty(&tab.id, cx);
        }
        !is_private(&tab.id)
            && state_of::<D>(&tab.state).is_some_and(|state| {
                state.item_id().is_some() || !D::same(&state.saved(), &D::default().saved())
            })
    }

    fn confirm_close_tab(&self, tab: &TabRecord, cx: &mut App) -> Option<Task<bool>> {
        if viewed(&tab.id, cx) {
            return self.confirm_close(&tab.id, cx);
        }
        let state = state_of::<D>(&tab.state)?;
        let args = CollectionsItemArgs {
            item_id: state.item_id()?.to_owned(),
        };
        let call = client::call(D::GET_SAVED, (args,), cx);
        let ours = state.saved();
        Some(cx.spawn(async move |cx| {
            if call.wait().await.is_ok_and(|saved| D::same(&ours, &saved)) {
                return true;
            }
            let prompt = cx.update(|cx| {
                cx.try_global::<Discard>()
                    .cloned()
                    .map(|discard| discard.0.confirm(1, cx))
            });
            match prompt {
                Some(task) => task.await,
                None => false,
            }
        }))
    }

    fn has_close_question(&self) -> bool {
        true
    }

    fn confirm_close(&self, tab_id: &str, cx: &mut App) -> Option<Task<bool>> {
        let view = cx.try_global::<Shared>()?.views.get(tab_id)?.clone();
        if !view.alive() {
            return None;
        }
        let window = cx.active_window()?;
        let dialog = OverlayRegistry::of(window.window_id(), cx)?.confirm;
        let (name, bound) = view.facts(cx)?;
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
        dialog.update(cx, |dialog, cx| {
            dialog.ask(
                question,
                move |choice, cx| match choice {
                    Choice::Secondary => {
                        answer.try_send(true).ok();
                    }
                    Choice::Confirm => view.save(answer, cx),
                    Choice::Cancel => {
                        answer.try_send(false).ok();
                    }
                },
                cx,
            );
        });
        Some(cx.spawn(async move |_| closed.recv().await.unwrap_or(false)))
    }

    // `drop_resources` leaves the private mark: windows share it, and the sender of a move drops
    // its copy around the time the receiver marks its own. Ids are never reused.
    fn drop_resources(&self, tab_id: &str, cx: &mut App) {
        if !cx.has_global::<Shared>() {
            return;
        }
        // A moved tab's entries may be the receiver's already; its runs are ours either way.
        let moved = held_anywhere(tab_id, cx);
        let shared = cx.global_mut::<Shared>();
        if !moved {
            shared.views.remove(tab_id);
            shared.dirty.remove(tab_id);
            shared.colours.remove(tab_id);
        }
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

    fn received(&self, tab_id: &str, incognito: bool) {
        set_private(tab_id, incognito);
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
        let badge = |icon: &str, message| TabBadge {
            icon: icon.to_owned().into(),
            tooltip: t(cx, message, &[]).into(),
        };
        if is_private(&tab.id) {
            return Some(badge(
                "eye-closed",
                studio::API_COMMON_INCOGNITO_CHIP_TOOLTIP,
            ));
        }
        // Answers a question about an unseen tab; every gRPC call has a body.
        (D::KIND == HttpState::KIND
            && state_of::<HttpState>(&tab.state).is_some_and(|state| state.has_body()))
        .then(|| badge("symbol-namespace", studio::TABS_REQUEST_HAS_BODY_TOOLTIP))
    }
}

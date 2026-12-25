//! The life of a request tab: its draft, the reads it follows, its environment and its save.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Pixels, Point, Render, Subscription,
    WeakEntity, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::clock::Clock;
use kira_core::slices::SliceWindow;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::run_state::observe_ops;
use kira_i18n::Translator;
use kira_i18n::message::Message;
use kira_query::client::{self, CallError, Keep};
use kira_query::error::error_text;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::environments::{BINDING_ACTIVE, BINDING_OFF, resolve_environment_id};
use kira_ui::forms::{InputSize, SuggestField};
use kira_ui::timer::Interval;
use kira_wire::Json;
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_SET_ENVIRONMENT, CollectionSummary, CollectionsItemArgs,
    CollectionsSetEnvironmentArgs, ENVIRONMENTS_SERVICE_EFFECTIVE, EnvironmentsEffectiveArgs,
};
use kira_wire::bridge::{ChosenFile, FILES_SERVICE_CHOOSE_OPEN, FileFilter, FilesChooseOpenArgs};
use kira_wire::environments::EffectiveVariable;
use kira_wire::model::{CollectionItem, Environment};
use serde::de::DeserializeOwned;

use super::{
    Draft, Extra, FieldSource, RequestDoc, Shared, SharedScope, VarPanel, VarScope, is_private,
    json_of, set_private, settle_write, state_of,
};
use crate::environments::{EnvData, ShowsError, run};
use crate::http::{Draft as SaveDraft, SaveAs, open_save};

/// The variables a request reads now: they depend on its collection and environment.
#[derive(Default)]
struct Effective {
    key: (String, String),
    rows: Option<Query<Vec<EffectiveVariable>>>,
    _subscription: Option<Subscription>,
}

struct Stored<S: 'static> {
    item_id: String,
    request: Option<Query<S>>,
    _subscription: Option<Subscription>,
}

/// What every request tab view holds.
pub(crate) struct TabCore<D: Draft> {
    pub tab_id: String,
    pub win_key: String,
    pub tabs: Entity<TabsStore>,
    pub window: AnyWindowHandle,
    pub state: D,
    pub data: EnvData,
    /// An incognito tab's environment choice, never stored.
    pub environment_override: Option<String>,
    pub scope: SharedScope,
    effective: Effective,
    stored: Stored<D::Saved>,
    /// The stored request the draft was last level with: a save states it, to catch a change
    /// made elsewhere.
    seen_saved: Option<D::Saved>,
    pub popover: Option<VarPanel>,
    /// Bottom right of the variables button as last drawn: the popover hangs from it.
    pub popover_anchor: Rc<Cell<Point<Pixels>>>,
    pub filter: Entity<InputState>,
    pub filter_open: bool,
    pub keys: Vec<kira_core::commands::Registration>,
    pub error: Option<String>,
    pub tr: Translator,
    /// Redraws the running time of the tab's operation.
    pub tick: Option<Interval>,
}

impl<D: Draft> TabCore<D> {
    pub(crate) fn new<V: 'static>(
        tab_id: &str,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let tabs = win.stores.tabs.clone();
        let state: D = tabs
            .read(cx)
            .tab(tab_id)
            .and_then(|tab| state_of(&tab.state))
            .unwrap_or_default();
        Self {
            tab_id: tab_id.to_owned(),
            win_key: win.key.clone(),
            tabs,
            window: window.window_handle(),
            state,
            data: EnvData::new(cx),
            environment_override: None,
            scope: SharedScope::default(),
            effective: Effective::default(),
            stored: Stored {
                item_id: String::new(),
                request: None,
                _subscription: None,
            },
            seen_saved: None,
            popover: None,
            filter: cx.new(|cx| InputState::new(window, cx)),
            filter_open: false,
            keys: Vec::new(),
            error: None,
            popover_anchor: Rc::default(),
            tr: Translator::new(Clock::locale(cx).clone()),
            tick: None,
        }
    }

    /// The URL or target input, completing variables.
    pub(crate) fn address<V: 'static>(
        &self,
        testid: &'static str,
        (label, placeholder): (Message, Message),
        value: String,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> (Entity<InputState>, Entity<SuggestField>) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t(cx, placeholder, &[]))
                .default_value(value)
        });
        let source = Rc::new(FieldSource {
            scope: self.scope.clone(),
            extra: Extra::None,
        });
        let field = cx.new(|cx| {
            SuggestField::new(testid, &input, source, window, cx)
                .label(t(cx, label, &[]))
                .size(InputSize::Kira)
        });
        (input, field)
    }
}

/// Runs `run` on the view once the current update is over.
pub(crate) fn later<V: 'static>(
    window: AnyWindowHandle,
    view: WeakEntity<V>,
    cx: &mut App,
    run: impl FnOnce(&mut V, &mut Window, &mut Context<V>) + 'static,
) {
    cx.defer(move |cx| {
        window
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| run(view, window, cx)).ok();
            })
            .ok();
    });
}

/// What a tab view shares with the tab strip and with the other request tabs.
pub(crate) trait RequestView: Render + ShowsError + Sized {
    type Draft: Draft;

    fn core(&self) -> &TabCore<Self::Draft>;
    fn core_mut(&mut self) -> &mut TabCore<Self::Draft>;
    /// Every variable the request names, resolved or not.
    fn used_names(&self) -> Vec<String>;
    /// Sets every widget that differs from the draft.
    fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// The variables changed under the editors.
    fn scope_changed(&mut self, cx: &mut Context<Self>);
    /// The protocol's own reads, after the shared ones.
    fn follow_more(&mut self, _cx: &mut Context<Self>) {}
    fn filter_rows(&mut self, text: &str, cx: &mut Context<Self>);
    fn title(&self, cx: &App) -> String;
    fn save_draft(&self) -> SaveDraft;
    fn write_call(
        &self,
        item_id: String,
        name: String,
        request: <Self::Draft as Draft>::Saved,
        expect: Option<<Self::Draft as Draft>::Saved>,
        expect_name: Option<String>,
        cx: &App,
    ) -> client::Call<CollectionItem>;

    fn env(&self) -> &EnvData {
        &self.core().data
    }

    fn env_mut(&mut self) -> &mut EnvData {
        &mut self.core_mut().data
    }

    fn tab_id(&self) -> &str {
        &self.core().tab_id
    }

    fn win_key(&self) -> &str {
        &self.core().win_key
    }

    fn window_of(&self) -> AnyWindowHandle {
        self.core().window
    }

    fn panel(&self) -> Option<&VarPanel> {
        self.core().popover.as_ref()
    }

    fn panel_mut(&mut self) -> &mut Option<VarPanel> {
        &mut self.core_mut().popover
    }

    /// The subscriptions every request view needs.
    fn follow_subscriptions(
        core: &TabCore<Self::Draft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut subscriptions = vec![
            cx.observe_in(&core.tabs, window, |this, _, window, cx| {
                this.follow_tab(window, cx)
            }),
            cx.subscribe_in(&core.filter, window, |this, filter, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = filter.read(cx).value().to_string();
                    this.filter_rows(&text, cx);
                }
            }),
            cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
                this.follow_reads(window, cx);
            }),
        ];
        subscriptions.extend(observe_ops(cx));
        subscriptions
    }

    /// Registers the built view and reads once it is in place.
    fn started(&self, window: &mut Window, cx: &mut Context<Self>) {
        Shared::watch_view(self.tab_id(), cx.weak_entity(), cx);
        // A cached answer sends no notify, so it is read here.
        cx.defer_in(window, |this, window, cx| {
            this.sync_widgets(window, cx);
            this.follow_reads(window, cx);
        });
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        let json = json_of(&self.core().state);
        let id = self.core().tab_id.clone();
        self.core().tabs.clone().update(cx, |tabs, cx| {
            tabs.patch_tab_state(&id, <Self::Draft as RequestDoc>::KIND, &json, true, cx);
        });
        self.publish(cx);
    }

    /// Applies a change the user made, stores it and brings the other widgets level.
    fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self::Draft),
    ) {
        let before = self.core().state.clone();
        apply(&mut self.core_mut().state);
        if self.core().state != before {
            self.persist(cx);
            self.sync_widgets(window, cx);
        }
        cx.notify();
    }

    /// The store renamed or moved the bound item.
    fn follow_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core();
        let Some(stored) = core.tabs.read(cx).tab(&core.tab_id) else {
            return;
        };
        let text = |key: &str| stored.state.get(key).and_then(Json::as_str);
        let item = text("itemId").map(str::to_owned);
        let name = text("name").unwrap_or_default().to_owned();
        if item.as_deref() != core.state.item_id() || name != core.state.name() {
            self.core_mut().state.bind(item, name);
            self.publish(cx);
            self.follow_reads(window, cx);
            cx.notify();
        }
    }

    /// Keeps the variables, saved-request and protocol reads on the request's current targets.
    fn follow_reads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_variables(cx);
        self.read_stored(cx);
        self.follow_scope(window, cx);
        self.follow_saved(cx);
        self.follow_more(cx);
    }

    fn read_variables(&mut self, cx: &mut Context<Self>) {
        let key = (self.collection_id(cx), self.display_environment(cx));
        let effective = &self.core().effective;
        if effective.rows.is_some() && effective.key == key {
            return;
        }
        let args = EnvironmentsEffectiveArgs {
            environment_id: key.1.clone(),
            collection_id: key.0.clone(),
        };
        let rows = Key::new(ENVIRONMENTS_SERVICE_EFFECTIVE, &(args,))
            .ok()
            .map(|k| Query::new(&k, Keep::WhileOpen, cx));
        let subscription = rows.as_ref().map(|q| q.observe(cx));
        self.core_mut().effective = Effective {
            key,
            rows,
            _subscription: subscription,
        };
    }

    fn read_stored(&mut self, cx: &mut Context<Self>) {
        let item = self.core().state.item_id().unwrap_or_default().to_owned();
        if self.core().stored.item_id == item {
            return;
        }
        let request = (!item.is_empty())
            .then(|| {
                let args = CollectionsItemArgs {
                    item_id: item.clone(),
                };
                Key::new(<Self::Draft as Draft>::GET_SAVED, &(args,))
                    .ok()
                    .map(|k| Query::new(&k, Keep::WhileOpen, cx))
            })
            .flatten();
        let subscription = request.as_ref().map(|q| q.observe(cx));
        let core = self.core_mut();
        core.stored = Stored {
            item_id: item,
            request,
            _subscription: subscription,
        };
        core.seen_saved = None;
    }

    fn follow_scope(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rows) = self
            .core()
            .effective
            .rows
            .as_ref()
            .and_then(|q| q.state(cx).data.cloned())
        else {
            return;
        };
        let mut next = VarScope::default();
        next.set(&rows);
        if self.core().scope.borrow().values == next.values {
            return;
        }
        *self.core().scope.borrow_mut() = next;
        self.scope_changed(cx);
        self.sync_widgets(window, cx);
    }

    fn follow_saved(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.saved_request(cx).cloned() {
            let core = self.core();
            let ours = core.state.saved();
            let was_level = core
                .seen_saved
                .as_ref()
                .is_none_or(|seen| <Self::Draft as Draft>::same(&ours, seen));
            if was_level || <Self::Draft as Draft>::same(&ours, &next) {
                self.core_mut().seen_saved = Some(next);
            }
        }
        self.publish(cx);
    }

    fn saved_request<'a>(&'a self, cx: &'a App) -> Option<&'a <Self::Draft as Draft>::Saved> {
        let item = self.core().state.item_id();
        if item.is_some_and(|id| self.env().orphaned(id, cx)) {
            return None;
        }
        self.core()
            .stored
            .request
            .as_ref()
            .and_then(|q| q.state(cx).data)
    }

    /// Whether the saved row is still on the way.
    fn loading_saved(&self, cx: &App) -> bool {
        self.core()
            .stored
            .request
            .as_ref()
            .is_some_and(|q| q.state(cx).loading)
    }

    fn bound(&self, cx: &App) -> bool {
        self.core().state.item_id().is_some() && self.saved_request(cx).is_some()
    }

    fn dirty(&self, cx: &App) -> bool {
        let ours = self.core().state.saved();
        match self.saved_request(cx) {
            Some(saved) => !<Self::Draft as Draft>::same(&ours, saved),
            // A bound row not read is unknown: ask rather than drop edits.
            None => {
                self.core().state.item_id().is_some()
                    || !<Self::Draft as Draft>::same(&ours, &<Self::Draft>::default().saved())
            }
        }
    }

    /// Tells the tab strip about the draft and its environment colour.
    fn publish(&self, cx: &mut Context<Self>) {
        let dirty = self.dirty(cx);
        let colour = self.environment_colour(cx);
        let tab_id = self.tab_id().to_owned();
        // Touching the global redraws every window's strip: only a change does.
        Shared::publish(tab_id, dirty, colour, cx);
    }

    /// The name to show and whether a save has a target.
    fn close_facts(&self, cx: &App) -> (String, bool) {
        (self.title(cx), self.bound(cx))
    }

    /// Saves into the bound item, or asks where to.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Unread, a bound request would look unbound and be saved as a second row.
        if is_private(self.tab_id()) || self.loading_saved(cx) {
            return;
        }
        if self.bound(cx) {
            self.write_saved(None, false, window, cx);
        } else {
            self.open_save_as(None, window, cx);
        }
    }

    /// The save a close asks for: `done` hears whether the request is stored afterwards.
    fn save_then(&mut self, done: Option<async_channel::Sender<bool>>, cx: &mut Context<Self>) {
        later(
            self.window_of(),
            cx.weak_entity(),
            cx,
            |view, window, cx| {
                if view.loading_saved(cx) {
                    if let Some(done) = done {
                        done.try_send(false).ok();
                    }
                } else if view.bound(cx) {
                    view.write_saved(done, false, window, cx);
                } else {
                    view.open_save_as(done, window, cx);
                }
            },
        );
    }

    /// Saves an unbound request under a name and place the person picks.
    fn open_save_as(
        &mut self,
        done: Option<async_channel::Sender<bool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.weak_entity();
        let save = SaveAs {
            tab_id: self.tab_id().to_owned(),
            draft: self.save_draft(),
            name: self.title(cx),
            bind: Rc::new(move |item_id, name, window, cx| {
                weak.update(cx, |view, cx| view.bind_saved(item_id, name, window, cx))
                    .ok();
            }),
            done,
        };
        let key = self.win_key().to_owned();
        // The close question's dialog is still closing: open after it.
        window.defer(cx, move |window, cx| open_save(&key, save, window, cx));
    }

    /// The new row a save-as made is this tab's now.
    fn bind_saved(
        &mut self,
        item_id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = self.core().state.saved();
        self.core_mut().seen_saved = Some(saved);
        self.change(window, cx, |state| state.bind(Some(item_id), name));
    }

    /// `done` hears whether the request is stored now; `force` drops the conflict check.
    fn write_saved(
        &mut self,
        done: Option<async_channel::Sender<bool>>,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item_id) = self.core().state.item_id().map(str::to_owned) else {
            return;
        };
        let held = self.core().state.name().to_owned();
        let name = if held.is_empty() {
            self.title(cx)
        } else {
            held.clone()
        };
        let request = self.core().state.saved();
        let expect = (!force).then(|| self.core().seen_saved.clone()).flatten();
        let expect_name = (!force).then_some(held);
        let call = self.write_call(
            item_id.clone(),
            name,
            request.clone(),
            expect,
            expect_name,
            cx,
        );
        settle_write(
            call,
            move |view: &mut Self, cx| {
                // The sent draft is the stored row now: no reread to wait for.
                let args = CollectionsItemArgs { item_id };
                if let Ok(key) = Key::new(<Self::Draft as Draft>::GET_SAVED, &(args,)) {
                    client::set(&key, request.clone(), cx);
                }
                view.core_mut().seen_saved = Some(request);
                view.publish(cx);
            },
            done,
            window,
            cx,
        );
    }

    fn toggle_incognito(&mut self, cx: &mut Context<Self>) {
        let tab_id = self.tab_id().to_owned();
        set_private(&tab_id, !is_private(&tab_id));
        self.core_mut().environment_override = None;
        self.core()
            .tabs
            .clone()
            .update(cx, |tabs, cx| tabs.save_now(cx));
        self.publish(cx);
        cx.notify();
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let core = self.core_mut();
        core.filter_open = !core.filter_open;
        if !core.filter_open {
            let filter = core.filter.clone();
            filter.update(cx, |f, cx| f.set_value("", window, cx));
            self.filter_rows("", cx);
        }
        cx.notify();
    }

    /// Asks for one file; `chosen` runs unless the person cancels.
    fn choose_file(
        &mut self,
        title: String,
        filters: Vec<FileFilter>,
        window: &mut Window,
        cx: &mut Context<Self>,
        chosen: impl FnOnce(&mut Self, ChosenFile, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let args = FilesChooseOpenArgs { title, filters };
        let call = client::call(FILES_SERVICE_CHOOSE_OPEN, (args,), cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = call.wait().await;
            this.update_in(cx, |this, window, cx| match answer {
                Ok(picked) => {
                    if let Some(file) = picked.file.filter(|_| !picked.canceled) {
                        chosen(this, file, window, cx);
                    }
                }
                Err(error) => {
                    this.show_error(Some(error_text(&error)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn clear_error(&mut self) {
        self.show_error(None);
    }

    /// The collection holding the bound item, `""` for a scratch request.
    fn collection_id(&self, cx: &App) -> String {
        let Some(item) = self.core().state.item_id() else {
            return String::new();
        };
        self.env()
            .items(cx)
            .iter()
            .find(|i| i.id == item)
            .map(|i| i.collection_id.clone())
            .unwrap_or_default()
    }

    fn environments<'a>(&'a self, cx: &'a App) -> &'a [Environment] {
        self.env().environments(cx)
    }

    fn collection<'a>(&'a self, cx: &'a App) -> Option<&'a CollectionSummary> {
        let id = self.collection_id(cx);
        self.env().collections(cx).iter().find(|c| c.id == id)
    }

    /// What the environment picker shows: off, active or a file stem.
    fn binding(&self, cx: &App) -> String {
        let chosen = self.core().environment_override.clone();
        let Some(item_binding) = self.collection(cx).map(|c| c.environment.clone()) else {
            return chosen.unwrap_or_else(|| self.core().state.environment().to_owned());
        };
        // A collection with no binding reads none, as the backend does.
        chosen.unwrap_or(item_binding)
    }

    /// The environment the panel and the field hints read.
    fn display_environment(&self, cx: &App) -> String {
        resolve_environment_id(self.environments(cx), &self.binding(cx), None)
    }

    /// The environment a call reads: a collection one passes the app's active one, since the
    /// backend applies the collection's binding.
    fn send_environment(&self, collection_id: &str, cx: &App) -> String {
        let binding = if collection_id.is_empty() {
            self.core().state.environment()
        } else {
            BINDING_ACTIVE
        };
        let chosen = self.core().environment_override.as_deref();
        resolve_environment_id(self.environments(cx), binding, chosen)
    }

    /// The colour of the environment in use, by its theme name.
    fn environment_colour(&self, cx: &App) -> Option<String> {
        let id = self.display_environment(cx);
        self.environments(cx)
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.color.clone())
            .filter(|c| !c.is_empty())
    }

    fn select_binding(&mut self, binding: String, window: &mut Window, cx: &mut Context<Self>) {
        let private = is_private(self.tab_id());
        if private && binding == BINDING_ACTIVE {
            self.core_mut().environment_override = None;
        } else if private && binding == BINDING_OFF {
            self.core_mut().environment_override = Some(binding);
        } else if let Some(collection) = self.collection(cx).map(|c| c.id.clone()) {
            self.core_mut().environment_override = None;
            let call = client::call(
                COLLECTIONS_SERVICE_SET_ENVIRONMENT,
                (CollectionsSetEnvironmentArgs {
                    collection_id: collection,
                    binding,
                },),
                cx,
            );
            // The tree holds the binding, so it is read again.
            run(call, cx, |view, result, cx| {
                crate::ops::refresh(cx);
                view.show_error(result.err().map(|e| error_text(&e)));
            });
        } else {
            self.core_mut().environment_override = None;
            self.change(window, cx, |state| state.set_environment(binding));
        }
        self.follow_reads(window, cx);
        cx.notify();
    }

    /// Reads the variables a call resolves against, then makes it: `start` returns no call when
    /// it must not leave, `failed` hears a read that did not answer.
    fn run_resolved<R: DeserializeOwned + 'static>(
        &mut self,
        start: impl FnOnce(
            &mut Self,
            VarScope,
            String,
            String,
            &mut Context<Self>,
        ) -> Option<client::Call<R>>
        + 'static,
        failed: fn(&mut Self, String, &mut Context<Self>),
        settle: impl FnOnce(&mut Self, Result<R, CallError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Task<()> {
        let collection_id = self.collection_id(cx);
        let environment_id = self.send_environment(&collection_id, cx);
        // Cache first, as long as no write has made the shown answer stale.
        let effective = &self.core().effective;
        let shown = effective.rows.as_ref().filter(|rows| {
            let state = rows.state(cx);
            effective.key == (collection_id.clone(), environment_id.clone()) && !state.refreshing
        });
        let cached = shown.and_then(|rows| rows.shared(cx));
        let rows = cached.is_none().then(|| {
            client::call(
                ENVIRONMENTS_SERVICE_EFFECTIVE,
                (EnvironmentsEffectiveArgs {
                    environment_id: environment_id.clone(),
                    collection_id: collection_id.clone(),
                },),
                cx,
            )
        });
        cx.spawn(async move |this, cx| {
            let rows = match (cached, rows) {
                (Some(rows), _) => Ok(rows),
                (None, Some(rows)) => rows.wait().await.map(Arc::new),
                (None, None) => return,
            };
            let Ok(call) = this.update(cx, |view, cx| match rows {
                Ok(rows) => {
                    let mut scope = VarScope::default();
                    scope.set(&rows);
                    start(view, scope, collection_id, environment_id, cx)
                }
                Err(error) => {
                    failed(view, error_text(&error), cx);
                    None
                }
            }) else {
                return;
            };
            let Some(call) = call else {
                return;
            };
            let answer = call.wait().await;
            this.update(cx, |view, cx| settle(view, answer, cx)).ok();
        })
    }
}

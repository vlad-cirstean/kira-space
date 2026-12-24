//! One request tab: its state, the reads it follows and the widgets over both.

use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, IntoElement as _,
    ParentElement as _, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::slices::SliceWindow;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_query::client::{self, CallError, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::api::request::{BinaryFile, FormRow, HttpState, same_saved};
use kira_studio::api::url;
use kira_studio::environments::{BINDING_ACTIVE, BINDING_OFF, environment_name};
use kira_ui::forms::InputSize;
use kira_ui::forms::{FieldRow, SuggestField};
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_GET_REQUEST, COLLECTIONS_SERVICE_SAVE_REQUEST,
    COLLECTIONS_SERVICE_SET_ENVIRONMENT, ChosenFile, CollectionSummary, CollectionsItemArgs,
    CollectionsSaveRequestArgs, CollectionsSetEnvironmentArgs, ENVIRONMENTS_SERVICE_EFFECTIVE,
    EnvironmentsEffectiveArgs, FILES_SERVICE_CHOOSE_OPEN, FilesChooseOpenArgs,
};
use kira_wire::environments::EffectiveVariable;
use kira_wire::model::SavedRequest;

use crate::curl::parse_curl;
use crate::environments::{EnvData, ShowsError};
use crate::raw_text;
use crate::tabs::HTTP;

use super::body::Editors;
use super::popover::VarPanel;
use super::send::{Run, resolve_request, unresolved};
use super::settings::SettingsInputs;
use super::tables::Tables;
use super::variables::{Extra, FieldSource, SharedScope};
use super::{Shared, json_of, state_of, title_of};

/// The variables a request reads now: they depend on its collection and environment.
struct Effective {
    key: (String, String),
    rows: Option<Query<Vec<EffectiveVariable>>>,
    _subscription: Option<Subscription>,
}

struct Saved {
    item_id: String,
    request: Option<Query<SavedRequest>>,
    _subscription: Option<Subscription>,
}

pub(crate) struct HttpView {
    pub(super) tab_id: String,
    pub(super) win_key: String,
    pub(super) tabs: Entity<TabsStore>,
    pub(super) window: AnyWindowHandle,
    pub(super) state: HttpState,
    pub(super) data: EnvData,
    /// An incognito tab's environment choice, never stored.
    pub(super) environment_override: Option<String>,
    pub(super) scope: SharedScope,
    effective: Effective,
    saved: Saved,
    /// The stored request the draft was last level with: a save states it, to catch a change
    /// made elsewhere.
    seen_saved: Option<SavedRequest>,
    pub(super) url: Entity<InputState>,
    pub(super) url_field: Entity<SuggestField>,
    pub(super) tables: Tables,
    pub(super) editors: Editors,
    pub(super) filter: Entity<InputState>,
    pub(super) settings: SettingsInputs,
    pub(super) run: Run,
    pub(super) popover: Option<VarPanel>,
    pub(super) jar_error: Option<gpui::SharedString>,
    pub(super) filter_open: bool,
    pub(super) keys: Vec<kira_core::commands::Registration>,
    /// The response area's editor and its own choices.
    pub(super) response: super::response::ResponseArea,
    pub(super) error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl ShowsError for HttpView {
    fn show_error(&mut self, error: Option<String>) {
        self.error = error;
    }
}

impl HttpView {
    pub(crate) fn new(
        tab_id: &str,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tabs = win.stores.tabs.clone();
        let state = tabs
            .read(cx)
            .tab(tab_id)
            .and_then(|tab| state_of(&tab.state))
            .unwrap_or_default();
        let scope = SharedScope::default();
        let url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t(cx, studio::HTTP_URL_EXAMPLE, &[]))
                .default_value(state.url.clone())
        });
        let source = Rc::new(FieldSource {
            scope: scope.clone(),
            extra: Extra::None,
        });
        let url_field = cx.new(|cx| {
            SuggestField::new("http-url", &url, source, window, cx)
                .label(t(cx, studio::HTTP_URL_LABEL, &[]))
                .size(InputSize::Fluid)
        });
        let filter = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&url, window, |this, url, event: &InputEvent, window, cx| {
                this.url_event(url, event, window, cx);
            }),
            cx.observe_in(&tabs, window, |this, _, window, cx| {
                this.follow_tab(window, cx)
            }),
            cx.subscribe_in(&filter, window, |this, filter, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = filter.read(cx).value().to_string();
                    this.tables.set_filter(&text, cx);
                }
            }),
            cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
                this.follow_reads(window, cx);
            }),
        ];
        let data = EnvData::new(cx);
        let tables = Tables::new(&scope, window, cx);
        let editors = Editors::new(&state, window, cx);
        let settings = SettingsInputs::new(window, cx);
        let response = super::response::ResponseArea::new(window, cx);
        let view = Self {
            tab_id: tab_id.to_owned(),
            win_key: win.key.clone(),
            tabs,
            window: window.window_handle(),
            state,
            data,
            environment_override: None,
            scope,
            effective: Effective {
                key: Default::default(),
                rows: None,
                _subscription: None,
            },
            saved: Saved {
                item_id: String::new(),
                request: None,
                _subscription: None,
            },
            seen_saved: None,
            url,
            url_field,
            tables,
            editors,
            filter,
            settings,
            run: Run::default(),
            popover: None,
            jar_error: None,
            filter_open: false,
            keys: Vec::new(),
            response,
            error: None,
            _subscriptions: subscriptions,
        };
        let weak = cx.weak_entity();
        cx.default_global::<Shared>()
            .views
            .insert(view.tab_id.clone(), weak);
        // A cached answer sends no notify, so it is read here.
        cx.defer_in(window, |this, window, cx| {
            this.sync_widgets(window, cx);
            this.follow_reads(window, cx);
        });
        view
    }

    /// Applies a change the user made, stores it and brings the other widgets level.
    pub(super) fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut HttpState),
    ) {
        let before = self.state.clone();
        apply(&mut self.state);
        if self.state != before {
            self.persist(cx);
            self.sync_widgets(window, cx);
        }
        cx.notify();
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        let json = json_of(&self.state);
        let id = self.tab_id.clone();
        self.tabs.update(cx, |tabs, cx| {
            tabs.patch_tab_state(&id, HTTP, &json, true, cx);
        });
        self.publish(cx);
    }

    /// Sets every widget that differs from the state.
    pub(super) fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.url.read(cx).value() != self.state.url.as_str() {
            let text = self.state.url.clone();
            self.url
                .update(cx, |url, cx| url.set_value(text, window, cx));
        }
        self.settings.sync(&self.state, window, cx);
        self.tables.sync(&self.state, window, cx);
        self.editors.sync(&self.state, &self.scope, window, cx);
    }

    /// The store renamed or moved the bound item.
    fn follow_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(stored) = self.tabs.read(cx).tab(&self.tab_id) else {
            return;
        };
        let text = |key: &str| stored.state.get(key).and_then(kira_wire::Json::as_str);
        let item = text("itemId").map(str::to_owned);
        let name = text("name").unwrap_or_default().to_owned();
        if item != self.state.item_id || name != self.state.name {
            self.state.item_id = item;
            self.state.name = name;
            self.publish(cx);
            self.follow_reads(window, cx);
            cx.notify();
        }
    }

    /// The collection holding the bound item, `""` for a scratch request.
    pub(super) fn collection_id(&self, cx: &App) -> String {
        let Some(item) = self.state.item_id.as_deref() else {
            return String::new();
        };
        self.data
            .items(cx)
            .iter()
            .find(|i| i.id == item)
            .map(|i| i.collection_id.clone())
            .unwrap_or_default()
    }

    pub(super) fn environments<'a>(&'a self, cx: &'a App) -> &'a [kira_wire::model::Environment] {
        self.data.environments(cx)
    }

    pub(super) fn collection<'a>(&'a self, cx: &'a App) -> Option<&'a CollectionSummary> {
        let id = self.collection_id(cx);
        self.data.collections(cx).iter().find(|c| c.id == id)
    }

    /// What the environment picker shows: off, active or a file stem.
    pub(super) fn binding(&self, cx: &App) -> String {
        let Some(item_binding) = self.collection(cx).map(|c| c.environment.clone()) else {
            return self
                .environment_override
                .clone()
                .unwrap_or_else(|| self.state.environment.clone());
        };
        let binding = if item_binding.is_empty() {
            BINDING_ACTIVE.to_owned()
        } else {
            item_binding
        };
        self.environment_override.clone().unwrap_or(binding)
    }

    /// The environment the panel and the field hints read.
    pub(super) fn display_environment(&self, cx: &App) -> String {
        kira_studio::environments::resolve_environment_id(
            self.environments(cx),
            &self.binding(cx),
            None,
        )
    }

    /// The colour of the environment in use, by its theme name.
    pub(super) fn environment_colour(&self, cx: &App) -> Option<String> {
        let id = self.display_environment(cx);
        self.environments(cx)
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.color.clone())
            .filter(|c| !c.is_empty())
    }

    pub(super) fn select_binding(
        &mut self,
        binding: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if super::is_private(&self.tab_id) && binding == BINDING_ACTIVE {
            self.environment_override = None;
        } else if super::is_private(&self.tab_id) && binding == BINDING_OFF {
            self.environment_override = Some(binding);
        } else if let Some(collection) = self.collection(cx).map(|c| c.id.clone()) {
            self.environment_override = None;
            let call = client::call(
                COLLECTIONS_SERVICE_SET_ENVIRONMENT,
                (CollectionsSetEnvironmentArgs {
                    collection_id: collection,
                    binding,
                },),
                cx,
            );
            crate::environments::report(call, cx);
        } else {
            self.environment_override = None;
            self.change(window, cx, |state| state.environment = binding);
        }
        self.follow_reads(window, cx);
        cx.notify();
    }

    /// Keeps the variables and saved-request reads on the request's current targets.
    fn follow_reads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = (self.collection_id(cx), self.display_environment(cx));
        if self.effective.rows.is_none() || self.effective.key != key {
            let args = EnvironmentsEffectiveArgs {
                environment_id: key.1.clone(),
                collection_id: key.0.clone(),
            };
            let rows = Key::new(ENVIRONMENTS_SERVICE_EFFECTIVE, &(args,))
                .ok()
                .map(|k| Query::new(&k, Keep::WhileOpen, cx));
            let subscription = rows.as_ref().map(|q| q.observe(cx));
            self.effective = Effective {
                key,
                rows,
                _subscription: subscription,
            };
        }
        let item = self.state.item_id.clone().unwrap_or_default();
        if self.saved.item_id != item {
            let request = (!item.is_empty())
                .then(|| {
                    let args = CollectionsItemArgs {
                        item_id: item.clone(),
                    };
                    Key::new(COLLECTIONS_SERVICE_GET_REQUEST, &(args,))
                        .ok()
                        .map(|k| Query::new(&k, Keep::WhileOpen, cx))
                })
                .flatten();
            let subscription = request.as_ref().map(|q| q.observe(cx));
            self.saved = Saved {
                item_id: item,
                request,
                _subscription: subscription,
            };
            self.seen_saved = None;
        }
        self.follow_scope(window, cx);
        self.follow_saved(cx);
    }

    fn follow_scope(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rows) = self
            .effective
            .rows
            .as_ref()
            .and_then(|q| q.state(cx).data.cloned())
        else {
            return;
        };
        let mut next = super::variables::Scope::default();
        next.set(&rows);
        if self.scope.borrow().values == next.values {
            return;
        }
        *self.scope.borrow_mut() = next;
        self.editors.scope_changed(&self.scope, cx);
        self.sync_widgets(window, cx);
    }

    fn follow_saved(&mut self, cx: &mut Context<Self>) {
        let next = self.saved_request(cx).cloned();
        if let Some(next) = next {
            let ours = self.state.saved();
            let was_level = self
                .seen_saved
                .as_ref()
                .is_none_or(|seen| same_saved(&ours, seen));
            if was_level || same_saved(&ours, &next) {
                self.seen_saved = Some(next);
            }
        }
        self.publish(cx);
    }

    pub(super) fn saved_request<'a>(&'a self, cx: &'a App) -> Option<&'a SavedRequest> {
        self.saved.request.as_ref().and_then(|q| q.state(cx).data)
    }

    /// Whether the saved row is still on the way.
    pub(super) fn loading_saved(&self, cx: &App) -> bool {
        self.saved
            .request
            .as_ref()
            .is_some_and(|q| q.state(cx).loading)
    }

    pub(super) fn bound(&self, cx: &App) -> bool {
        self.state.item_id.is_some() && self.saved_request(cx).is_some()
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        match self.saved_request(cx) {
            Some(saved) => !same_saved(&self.state.saved(), saved),
            None => !same_saved(&self.state.saved(), &HttpState::default().saved()),
        }
    }

    /// Tells the tab strip about the draft and its environment colour.
    pub(super) fn publish(&mut self, cx: &mut Context<Self>) {
        let dirty = self.dirty(cx);
        let colour = self.environment_colour(cx);
        let shared = cx.default_global::<Shared>();
        let was = (
            shared.dirty.contains(&self.tab_id),
            shared.colours.get(&self.tab_id).map(ToString::to_string),
        );
        if was == (dirty, colour.clone()) {
            return;
        }
        if dirty {
            shared.dirty.insert(self.tab_id.clone());
        } else {
            shared.dirty.remove(&self.tab_id);
        }
        match colour {
            Some(c) => shared.colours.insert(self.tab_id.clone(), c.into()),
            None => shared.colours.remove(&self.tab_id),
        };
    }

    pub(super) fn title(&self, cx: &App) -> String {
        title_of(&self.state.name, &self.state.url, cx)
    }

    /// What the close question needs: the name to show and whether a save has a target.
    pub(crate) fn close_facts(&self, cx: &App) -> (String, bool) {
        (self.title(cx), self.bound(cx))
    }

    /// The references nothing fills, shown as the header chip.
    pub(super) fn unresolved_names(&self) -> Vec<kira_studio::api::template::Reference> {
        let resolved = resolve_request(&self.state, &self.scope.borrow().values, None);
        unresolved(&resolved.refs).into_iter().cloned().collect()
    }

    /// Every variable the request names, resolved or not.
    pub(super) fn used_names(&self) -> Vec<String> {
        resolve_request(&self.state, &self.scope.borrow().values, None)
            .refs
            .into_iter()
            .map(|r| r.name)
            .collect()
    }

    pub(super) fn unresolved_hint(&self, cx: &App) -> String {
        super::send::unresolved_hint(&self.unresolved_names().iter().collect::<Vec<_>>(), cx)
    }

    /// The URL is the only stored form of the parameters: a table edit rewrites its query.
    pub(super) fn params_edited(
        &mut self,
        rows: &[FieldRow],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = url::parse_query(url::split(&self.state.url).1);
        let real: Vec<&FieldRow> = rows
            .iter()
            .filter(|r| !r.name.is_empty() || !r.value.is_empty())
            .collect();
        let pairs: Vec<url::Pair> = real
            .iter()
            .enumerate()
            .map(|(at, r)| url::Pair {
                name: r.name.clone(),
                value: r.value.clone(),
                bare: before.get(at).is_some_and(|p| p.bare && p.name == r.name),
            })
            .collect();
        let descriptions: Vec<(String, String)> = real
            .iter()
            .map(|r| (r.name.clone(), r.description.clone()))
            .collect();
        let text = url::with_query(&self.state.url, &pairs);
        self.set_params(text, descriptions);
        self.persist(cx);
        self.sync_widgets(window, cx);
        self.publish(cx);
        cx.notify();
    }

    pub(super) fn set_form_row(
        &mut self,
        row: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut FormRow),
    ) {
        let Some(rows) = self.tables.edit_form(row, apply, cx) else {
            return;
        };
        self.change(window, cx, |state| state.form_data = rows);
    }

    /// Asks for one file; only its path, name and size come back.
    fn choose_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        chosen: impl FnOnce(&mut Self, ChosenFile, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let args = FilesChooseOpenArgs {
            title: t(cx, studio::HTTP_BODY_CHOOSE_FILE_LABEL, &[]),
            ..FilesChooseOpenArgs::default()
        };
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
                    this.error = Some(kira_query::error::error_text(&error));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn choose_form_file(
        &mut self,
        row: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose_file(window, cx, move |view, file, window, cx| {
            view.set_form_row(row, window, cx, |held| {
                held.path = file.path;
                held.file_name = file.name;
                held.file_size = file.size;
            });
        });
    }

    pub(super) fn choose_binary_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_file(window, cx, |view, file, window, cx| {
            view.change(window, cx, |state| {
                state.binary_file = Some(BinaryFile {
                    path: file.path,
                    name: file.name,
                    size: file.size,
                });
            });
        });
    }

    fn url_event(
        &mut self,
        url: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let text = url.read(cx).value().to_string();
                // A paste arrives as one change longer than a keystroke.
                if text.len() > self.state.url.len() + 1 && self.paste_curl(&text, window, cx) {
                    return;
                }
                if text != self.state.url {
                    self.change(window, cx, |state| state.url = text);
                }
            }
            InputEvent::PressEnter { .. } => self.send(cx),
            InputEvent::Blur | InputEvent::Focus => {}
        }
    }

    /// A pasted command replaces the request it was pasted into; `false` when it is not one.
    pub(super) fn paste_curl(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !crate::curl::looks_like_curl(text) {
            return false;
        }
        let Ok(parsed) = parse_curl(text) else {
            return false;
        };
        self.change(window, cx, |state| state.load(&parsed.request));
        true
    }

    pub(super) fn set_params(&mut self, url_text: String, pairs: Vec<(String, String)>) {
        self.state.url = url_text;
        self.state.param_descriptions =
            url::param_descriptions(pairs.iter().map(|(n, d)| (n.as_str(), d.as_str())));
    }

    /// Saves into the bound item, or asks where to.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if super::is_private(&self.tab_id) {
            return;
        }
        if self.bound(cx) {
            self.write_saved(None, false, window, cx);
        } else {
            super::open_save_as(self, None, window, cx);
        }
    }

    /// The save a close asks for: `done` hears whether the request is stored afterwards.
    pub(crate) fn save_then(
        &mut self,
        done: Option<async_channel::Sender<bool>>,
        cx: &mut Context<Self>,
    ) {
        let (handle, view) = (self.window, cx.weak_entity());
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| {
                        if view.bound(cx) {
                            view.write_saved(done, false, window, cx);
                        } else {
                            super::open_save_as(view, done, window, cx);
                        }
                    })
                    .ok();
                })
                .ok();
        });
    }

    /// The new row a save-as made is this tab's now.
    pub(super) fn bind_saved(
        &mut self,
        item_id: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seen_saved = Some(self.state.saved());
        self.change(window, cx, |state| {
            state.item_id = Some(item_id);
            state.name = name;
        });
    }

    pub(super) fn copy_as_curl(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let collection_id = self.collection_id(cx);
        let environment_id = self.send_environment(&collection_id, cx);
        let source = super::dialogs::CopySource {
            state: self.state.clone(),
            values: self.scope.borrow().values.clone(),
            collection_id,
            environment_id,
        };
        super::dialogs::open_copy(&self.win_key, source, window, cx);
    }

    pub(super) fn edit_raw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !raw_text::editable(self.state.body_mode) {
            return;
        }
        let source = super::edit_raw::RawSource {
            view: cx.weak_entity(),
            text: raw_text::generate(&self.state),
            mode: self.state.body_mode,
            url: self.state.url.clone(),
        };
        super::edit_raw::open_edit_raw(&self.win_key, source, window, cx);
    }

    pub(super) fn error_strip(&self, _: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.error.clone()?;
        Some(
            kira_ui::mark::mark(
                "http-request-error",
                gpui::div().child(
                    kira_ui::controls::alert(kira_ui::controls::AlertVariant::Error)
                        .child(kira_ui::mark::text(error)),
                ),
            )
            .into_any_element(),
        )
    }

    /// `done` hears whether the request is stored now; `force` drops the conflict check.
    pub(super) fn write_saved(
        &mut self,
        done: Option<async_channel::Sender<bool>>,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item_id) = self.state.item_id.clone() else {
            return;
        };
        let name = if self.state.name.is_empty() {
            self.title(cx)
        } else {
            self.state.name.clone()
        };
        let request = self.state.saved();
        let expect = (!force).then(|| self.seen_saved.clone()).flatten();
        let expect_name = (!force).then(|| self.state.name.clone());
        let call = client::call(
            COLLECTIONS_SERVICE_SAVE_REQUEST,
            (CollectionsSaveRequestArgs {
                item_id,
                name: name.clone(),
                request: request.clone(),
                expect,
                expect_name,
            },),
            cx,
        );
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            let stored = answer.is_ok();
            let refused = this.update(cx, |view, cx| match answer {
                Ok(_) => {
                    view.seen_saved = Some(request);
                    view.error = None;
                    client::invalidate(&kira_query::key::Prefix::service("CollectionsService"), cx);
                    view.publish(cx);
                    cx.notify();
                    None
                }
                Err(error) => Some(error),
            });
            match refused {
                Ok(Some(CallError::Remote(error))) if error.code == "E_CONFLICT" => {
                    handle
                        .update(cx, |_, window, cx| {
                            super::confirm_overwrite(this, error.message, done, window, cx);
                        })
                        .ok();
                    return;
                }
                Ok(Some(error)) => {
                    this.update(cx, |view, cx| {
                        view.error = Some(kira_query::error::error_text(&error));
                        cx.notify();
                    })
                    .ok();
                }
                _ => {}
            }
            if let Some(done) = done {
                done.send(stored).await.ok();
            }
        })
        .detach();
    }

    /// The display name of an environment binding that is a file stem.
    pub(super) fn environment_label(&self, stem: &str, cx: &App) -> String {
        self.environments(cx)
            .iter()
            .find(|e| kira_studio::environments::environment_stem(e) == stem)
            .map_or_else(|| environment_name(stem).to_owned(), |e| e.name.clone())
    }
}

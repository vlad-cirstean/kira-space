//! One gRPC request tab: its state, the reads it follows and the widgets over both.

use std::rc::Rc;

use gpui::{AnyWindowHandle, App, AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use kira_core::slices::SliceWindow;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::api::grpc::GrpcState;
use kira_studio::api::request::Row;
use kira_studio::api::template::{Reference, resolve};
use kira_studio::beautify;
use kira_ui::forms::{
    FieldRow, FieldTable, FieldTableSpec, FieldsChanged, InputSize, SuggestField,
};
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_GET_GRPC_REQUEST, COLLECTIONS_SERVICE_SAVE_GRPC_REQUEST,
    CollectionsItemArgs, CollectionsSaveGrpcRequestArgs, ENVIRONMENTS_SERVICE_EFFECTIVE,
    EnvironmentsEffectiveArgs,
};
use kira_wire::channels::GRPC_CALL;
use kira_wire::environments::EffectiveVariable;
use kira_wire::model::SavedGrpcRequest;

use super::call::CallRun;
use super::history::History;
use super::response::Messages;
use super::schema::{Schema, SchemaInputs};
use super::title_of;
use crate::environments::{EnvData, ShowsError};
use crate::request::{
    BodySource, Extra, FieldSource, Find, RequestView, Shared, SharedScope, VarPanel, VarScope,
    json_of, settle_write, state_of,
};
use crate::tabs::GRPC;

/// The variables a request reads now: they depend on its collection and environment.
struct Effective {
    key: (String, String),
    rows: Option<Query<Vec<EffectiveVariable>>>,
    _subscription: Option<Subscription>,
}

struct Saved {
    item_id: String,
    request: Option<Query<SavedGrpcRequest>>,
    _subscription: Option<Subscription>,
}

pub(crate) struct GrpcView {
    pub(super) tab_id: String,
    pub(super) win_key: String,
    pub(super) tabs: Entity<TabsStore>,
    pub(super) window: AnyWindowHandle,
    pub(super) state: GrpcState,
    pub(super) data: EnvData,
    pub(super) environment_override: Option<String>,
    pub(super) scope: SharedScope,
    effective: Effective,
    saved: Saved,
    /// The stored request the draft was last level with: a save states it, to catch a change
    /// made elsewhere.
    seen_saved: Option<SavedGrpcRequest>,
    pub(super) target: Entity<InputState>,
    pub(super) target_field: Entity<SuggestField>,
    pub(super) message: Entity<Editor>,
    message_shown: String,
    pub(super) beautify_error: Option<String>,
    pub(super) metadata: Entity<FieldTable>,
    pub(super) filter: Entity<InputState>,
    pub(super) filter_open: bool,
    pub(super) popover: Option<VarPanel>,
    pub(super) keys: Vec<kira_core::commands::Registration>,
    pub(super) run: CallRun,
    pub(super) schema: Schema,
    pub(super) schema_inputs: SchemaInputs,
    pub(super) history: History,
    pub(super) find: Find,
    pub(super) messages: Messages,
    pub(super) error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl ShowsError for GrpcView {
    fn show_error(&mut self, error: Option<String>) {
        self.error = error;
    }
}

fn metadata_spec(scope: &SharedScope, cx: &App) -> FieldTableSpec {
    let say = |m| gpui::SharedString::from(t(cx, m, &[]));
    let value = say(common::FIELD_VALUE_LABEL);
    let description = say(common::FIELD_DESCRIPTION_LABEL);
    let names = scope.clone();
    let values = scope.clone();
    FieldTableSpec {
        prefix: "grpc-metadata".into(),
        container_testid: "grpc-metadata-table".into(),
        name_label: say(common::FIELD_KEY_LABEL),
        value_label: value.clone(),
        description_label: description.clone(),
        name_placeholder: say(studio::GRPC_METADATA_NAME_PLACEHOLDER),
        value_placeholder: value,
        description_placeholder: description,
        enabled_name: say(studio::KEY_VALUE_ENABLED_ARIA),
        remove_name: say(common::ACTION_REMOVE_LABEL),
        show_enabled: true,
        name_source: Some(Rc::new(move |_| {
            Rc::new(FieldSource {
                scope: names.clone(),
                extra: Extra::MetadataName,
            })
        })),
        value_source: Some(Rc::new(move |name| {
            Rc::new(FieldSource {
                scope: values.clone(),
                extra: Extra::MetadataValue(name.clone()),
            })
        })),
        ..FieldTableSpec::default()
    }
}

fn rows_of(rows: &[FieldRow]) -> Vec<Row> {
    rows.iter()
        .map(|r| Row {
            name: r.name.clone(),
            value: r.value.clone(),
            enabled: r.enabled,
            description: r.description.clone(),
        })
        .collect()
}

impl GrpcView {
    pub(crate) fn new(
        tab_id: &str,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tabs = win.stores.tabs.clone();
        let state: GrpcState = tabs
            .read(cx)
            .tab(tab_id)
            .and_then(|tab| state_of(&tab.state))
            .unwrap_or_default();
        let scope = SharedScope::default();
        let target = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t(cx, studio::GRPC_TARGET_EXAMPLE, &[]))
                .default_value(state.target.clone())
        });
        let source = Rc::new(FieldSource {
            scope: scope.clone(),
            extra: Extra::None,
        });
        let target_field = cx.new(|cx| {
            SuggestField::new("grpc-target", &target, source, window, cx)
                .label(t(cx, studio::GRPC_TARGET_LABEL, &[]))
                .size(InputSize::Fluid)
        });
        let options = EditorOptions {
            language: EditorLanguage::Json,
            label: t(cx, common::BODY_LABEL, &[]).into(),
            flush: true,
            soft_wrap: true,
            auto_close: true,
            ..EditorOptions::default()
        };
        let message = Editor::new(options, state.message.clone(), window, cx);
        let spec = metadata_spec(&scope, cx);
        let metadata = cx.new(|cx| FieldTable::new(spec, window, cx));
        let filter = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(
                &target,
                window,
                |this, target, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        let text = target.read(cx).value().to_string();
                        this.change(window, cx, |state| state.target = text);
                    }
                    InputEvent::PressEnter { .. } => this.call(cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(&message, window, |this, editor, event, window, cx| {
                if matches!(event, EditorEvent::Changed) {
                    let value = editor.read(cx).text(cx).to_string();
                    this.message_shown.clone_from(&value);
                    this.beautify_error = None;
                    this.change(window, cx, |state| state.message = value);
                }
            }),
            cx.subscribe_in(
                &metadata,
                window,
                |this, table, _: &FieldsChanged, window, cx| {
                    let rows = rows_of(&table.read(cx).rows(cx));
                    this.change(window, cx, |state| state.metadata = rows);
                },
            ),
            cx.subscribe_in(&filter, window, |this, filter, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = filter.read(cx).value().to_string();
                    this.metadata
                        .update(cx, |table, cx| table.set_filter(&text, cx));
                }
            }),
            cx.observe_in(&tabs, window, |this, _, window, cx| {
                this.follow_tab(window, cx)
            }),
            cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
                this.follow_reads(window, cx);
            }),
            {
                let view = cx.weak_entity();
                hub::subscribe(GRPC_CALL, cx, move |push, cx| {
                    let Ok(event) = push.payload else {
                        return;
                    };
                    view.update(cx, |view, cx| view.apply_event(event, cx)).ok();
                })
            },
        ];
        let schema_inputs = SchemaInputs::new(window, cx);
        let history = History::new(window, cx);
        let find = Find::new(window, cx);
        let view = Self {
            tab_id: tab_id.to_owned(),
            win_key: win.key.clone(),
            tabs,
            window: window.window_handle(),
            message_shown: state.message.clone(),
            state,
            data: EnvData::new(cx),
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
            target,
            target_field,
            message,
            beautify_error: None,
            metadata,
            filter,
            filter_open: false,
            popover: None,
            keys: Vec::new(),
            run: CallRun::default(),
            schema: Schema::default(),
            schema_inputs,
            history,
            find,
            messages: Messages::default(),
            error: None,
            _subscriptions: subscriptions,
        };
        Shared::watch_view(&view.tab_id, cx.weak_entity(), cx);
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
        apply: impl FnOnce(&mut GrpcState),
    ) {
        let before = self.state.clone();
        apply(&mut self.state);
        if self.state != before {
            let json = json_of(&self.state);
            let id = self.tab_id.clone();
            self.tabs.update(cx, |tabs, cx| {
                tabs.patch_tab_state(&id, GRPC, &json, true, cx);
            });
            self.publish(cx);
            self.sync_widgets(window, cx);
        }
        cx.notify();
    }

    /// Sets every widget that differs from the state.
    pub(super) fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.target.read(cx).value() != self.state.target.as_str() {
            let text = self.state.target.clone();
            self.target
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if self.message_shown != self.state.message {
            self.message_shown.clone_from(&self.state.message);
            let next = self.state.message.clone();
            self.message
                .update(cx, |editor, cx| editor.set_text(&next, window, cx));
        }
        let descriptions = self.state.field_descriptions;
        let rows = &self.state.metadata;
        self.metadata.update(cx, |table, cx| {
            table.set_show_descriptions(descriptions, cx);
            if rows_of(&table.rows(cx)) != *rows {
                let next: Vec<FieldRow> = rows
                    .iter()
                    .map(|row| FieldRow {
                        id: 0,
                        name: row.name.clone(),
                        value: row.value.clone(),
                        description: row.description.clone(),
                        enabled: row.enabled,
                    })
                    .collect();
                table.set_rows(&next, window, cx);
            }
        });
        self.schema_inputs.sync(&self.state, window, cx);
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

    fn sync_reads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                    Key::new(COLLECTIONS_SERVICE_GET_GRPC_REQUEST, &(args,))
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
        self.follow_schema(cx);
        self.sync_history(cx);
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
        let mut next = VarScope::default();
        next.set(&rows);
        if self.scope.borrow().values == next.values {
            return;
        }
        *self.scope.borrow_mut() = next;
        self.scope_changed(cx);
        self.sync_widgets(window, cx);
    }

    fn scope_changed(&mut self, cx: &mut Context<Self>) {
        let source = Rc::new(BodySource::new(&self.scope, cx));
        self.message
            .update(cx, |editor, cx| editor.set_completions(source, cx));
    }

    fn follow_saved(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.saved_request(cx).cloned() {
            let ours = self.state.saved();
            let was_level = self.seen_saved.as_ref().is_none_or(|seen| ours == *seen);
            if was_level || ours == next {
                self.seen_saved = Some(next);
            }
        }
        self.publish(cx);
    }

    pub(super) fn saved_request<'a>(&'a self, cx: &'a App) -> Option<&'a SavedGrpcRequest> {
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
            Some(saved) => self.state.saved() != *saved,
            None => self.state.saved() != GrpcState::default().saved(),
        }
    }

    pub(super) fn publish(&mut self, cx: &mut Context<Self>) {
        self.publish_marks(self.dirty(cx), cx);
    }

    pub(super) fn title(&self, cx: &App) -> String {
        let s = &self.state;
        title_of(&s.name, &s.service, &s.method, &s.target, cx)
    }

    /// Every reference of the target, the enabled metadata and the message.
    fn references(&self) -> Vec<Reference> {
        let values = &self.scope.borrow().values;
        let pairs = self.state.wire_metadata();
        [self.state.target.as_str(), self.state.message.as_str()]
            .into_iter()
            .chain(
                pairs
                    .iter()
                    .flat_map(|p| [p.name.as_str(), p.value.as_str()]),
            )
            .flat_map(|field| resolve(field, values, None, false).1)
            .collect()
    }

    /// The references nothing fills, shown as the header chip.
    pub(super) fn unresolved_names(&self) -> Vec<Reference> {
        crate::http::unresolved(&self.references())
            .into_iter()
            .cloned()
            .collect()
    }

    /// Saves into the bound item, or asks where to.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::request::is_private(&self.tab_id) {
            return;
        }
        if self.bound(cx) {
            self.write_saved(None, false, window, cx);
        } else {
            super::open_save_as(self, None, window, cx);
        }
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

    pub(super) fn beautify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match beautify::json(&self.state.message, beautify::Mode::Indented) {
            Ok(next) => {
                self.beautify_error = None;
                self.change(window, cx, |state| state.message = next);
            }
            Err(_) => {
                self.beautify_error = Some(t(cx, studio::GRPC_MESSAGE_BEAUTIFY_FAILED_ERROR, &[]));
                cx.notify();
            }
        }
    }
}

impl RequestView for GrpcView {
    fn env(&self) -> &EnvData {
        &self.data
    }

    fn env_mut(&mut self) -> &mut EnvData {
        &mut self.data
    }

    fn tab_id(&self) -> &str {
        &self.tab_id
    }

    fn win_key(&self) -> &str {
        &self.win_key
    }

    fn window_of(&self) -> AnyWindowHandle {
        self.window
    }

    fn item_id(&self) -> Option<&str> {
        self.state.item_id.as_deref()
    }

    fn stored_environment(&self) -> &str {
        &self.state.environment
    }

    fn store_environment(&mut self, binding: String, window: &mut Window, cx: &mut Context<Self>) {
        self.change(window, cx, |state| state.environment = binding);
    }

    fn override_of(&self) -> Option<&str> {
        self.environment_override.as_deref()
    }

    fn override_mut(&mut self) -> &mut Option<String> {
        &mut self.environment_override
    }

    fn panel(&self) -> Option<&VarPanel> {
        self.popover.as_ref()
    }

    fn panel_mut(&mut self) -> &mut Option<VarPanel> {
        &mut self.popover
    }

    fn shown_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn used_names(&self) -> Vec<String> {
        self.references().into_iter().map(|r| r.name).collect()
    }

    /// Keeps the variables, saved-request, schema and history reads on the request's targets.
    fn follow_reads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_reads(window, cx);
    }

    fn close_facts(&self, cx: &App) -> (String, bool) {
        (self.title(cx), self.bound(cx))
    }

    fn save_then(&mut self, done: Option<async_channel::Sender<bool>>, cx: &mut Context<Self>) {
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

    fn write_saved(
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
        let args = CollectionsSaveGrpcRequestArgs {
            item_id,
            name,
            request: request.clone(),
            expect: (!force).then(|| self.seen_saved.clone()).flatten(),
            expect_name: (!force).then(|| self.state.name.clone()),
        };
        let call = client::call(COLLECTIONS_SERVICE_SAVE_GRPC_REQUEST, (args,), cx);
        settle_write(
            call,
            |view: &mut Self, cx| {
                view.seen_saved = Some(request);
                view.publish(cx);
            },
            done,
            window,
            cx,
        );
    }
}

//! One gRPC request tab: its state, the reads it follows and the widgets over both.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use kira_core::slices::SliceWindow;
use kira_core::text::{observe_locale, t};
use kira_editor::{Editor, EditorEvent, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client::{self};
use kira_query::hub;
use kira_studio::api::grpc::GrpcState;
use kira_studio::api::template::{Reference, resolve};
use kira_studio::beautify;
use kira_ui::forms::{FieldRow, FieldTable, FieldTableSpec, FieldsChanged, SuggestField};
use kira_wire::bridge::{COLLECTIONS_SERVICE_SAVE_GRPC_REQUEST, CollectionsSaveGrpcRequestArgs};
use kira_wire::channels::GRPC_CALL;
use kira_wire::model::CollectionItem;
use kira_wire::model::SavedGrpcRequest;

use super::call::CallRun;
use super::history::History;
use super::response::Messages;
use super::schema::{Schema, SchemaInputs};
use super::title_of;
use crate::environments::ShowsError;
use crate::http::{Draft as SaveDraft, rows_of};
use crate::request::{
    BodySource, Extra, FieldSource, Find, HistoryHost as _, RequestView, SharedScope, TabCore,
};

pub(crate) struct GrpcView {
    pub(super) core: TabCore<GrpcState>,
    pub(super) target: Entity<InputState>,
    pub(super) target_field: Entity<SuggestField>,
    pub(super) message: Entity<Editor>,
    message_shown: String,
    pub(super) beautify_error: Option<String>,
    pub(super) metadata: Entity<FieldTable>,
    pub(super) run: CallRun,
    pub(super) schema: Schema,
    pub(super) schema_inputs: SchemaInputs,
    pub(super) history: History,
    pub(super) find: Find,
    pub(super) messages: Messages,
    _subscriptions: Vec<Subscription>,
}

impl ShowsError for GrpcView {
    fn show_error(&mut self, error: Option<String>) {
        self.core.error = error;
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

impl GrpcView {
    pub(crate) fn new(
        tab_id: &str,
        win: &SliceWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let core = TabCore::<GrpcState>::new(tab_id, win, window, cx);
        let state = &core.state;
        let (target, target_field) = core.address(
            "grpc-target",
            (studio::GRPC_TARGET_LABEL, studio::GRPC_TARGET_EXAMPLE),
            state.target.clone(),
            window,
            cx,
        );
        let options = EditorOptions {
            language: EditorLanguage::Json,
            label: t(cx, common::BODY_LABEL, &[]).into(),
            flush: true,
            soft_wrap: true,
            auto_close: true,
            ..EditorOptions::default()
        };
        let message = Editor::new(options, state.message.clone(), window, cx);
        let message_shown = state.message.clone();
        let spec = metadata_spec(&core.scope, cx);
        let metadata = cx.new(|cx| FieldTable::new(spec, window, cx));
        let mut subscriptions = vec![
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
            {
                let view = cx.weak_entity();
                hub::subscribe(GRPC_CALL, cx, move |push, cx| {
                    view.update(cx, |view, cx| match push.payload {
                        Ok(event) => view.apply_event(event, cx),
                        Err(error) => {
                            let call_id = push.refused.as_ref().and_then(|v| v.get("callId"));
                            let call_id = call_id.and_then(|v| v.as_str());
                            view.refused_event(call_id, error.to_string(), cx);
                        }
                    })
                    .ok();
                })
            },
        ];
        subscriptions.push(observe_locale(cx, |this: &mut Self, cx| {
            let spec = metadata_spec(&this.core.scope, cx);
            this.metadata.update(cx, |table, cx| table.respec(spec, cx));
        }));
        subscriptions.extend(Self::follow_subscriptions(&core, window, cx));
        // A closed tab's Describe is not left running.
        subscriptions.push(cx.on_release(|this: &mut Self, cx| {
            if let Some(op) = this.schema.op.take() {
                kira_studio::data::cancel(&op, cx);
            }
        }));
        let schema_inputs = SchemaInputs::new(window, cx);
        let history = History::new(window, cx);
        let find = Find::new(window, cx);
        let view = Self {
            core,
            message_shown,
            target,
            target_field,
            message,
            beautify_error: None,
            metadata,
            run: CallRun::default(),
            schema: Schema::default(),
            schema_inputs,
            history,
            find,
            messages: Messages::default(),
            _subscriptions: subscriptions,
        };
        view.started(window, cx);
        view
    }

    /// Every reference of the target, the enabled metadata and the message.
    fn references(&self) -> Vec<Reference> {
        let values = &self.core.scope.borrow().values;
        let pairs = self.core.state.wire_metadata();
        [
            self.core.state.target.as_str(),
            self.core.state.message.as_str(),
        ]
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

    pub(super) fn beautify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match beautify::json(&self.core.state.message, beautify::Mode::Indented) {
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
    type Draft = GrpcState;

    fn core(&self) -> &TabCore<GrpcState> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut TabCore<GrpcState> {
        &mut self.core
    }

    fn used_names(&self) -> Vec<String> {
        self.references().into_iter().map(|r| r.name).collect()
    }

    /// Sets every widget that differs from the state.
    fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.target.read(cx).value() != self.core.state.target.as_str() {
            let text = self.core.state.target.clone();
            self.target
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if self.message_shown != self.core.state.message {
            self.message_shown.clone_from(&self.core.state.message);
            let next = self.core.state.message.clone();
            self.message
                .update(cx, |editor, cx| editor.set_text(&next, window, cx));
        }
        let descriptions = self.core.state.field_descriptions;
        let rows = &self.core.state.metadata;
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
        self.schema_inputs.sync(&self.core.state, window, cx);
    }

    fn scope_changed(&mut self, cx: &mut Context<Self>) {
        let source = Rc::new(BodySource::new(&self.core.scope, cx));
        let tints = BodySource::tints(self.core.scope.clone());
        self.message.update(cx, |editor, cx| {
            editor.set_completions(source.clone(), cx);
            editor.set_hover(source, cx);
            editor.set_tints(tints, cx);
        });
    }

    fn follow_more(&mut self, cx: &mut Context<Self>) {
        self.follow_schema(cx);
        self.follow_history(self.run.recorded, cx);
    }

    fn filter_rows(&mut self, text: &str, cx: &mut Context<Self>) {
        self.metadata
            .update(cx, |table, cx| table.set_filter(text, cx));
    }

    fn title(&self, cx: &App) -> String {
        let s = &self.core.state;
        title_of(&s.name, &s.service, &s.method, &s.target, cx)
    }

    fn save_draft(&self) -> SaveDraft {
        SaveDraft::Grpc(Box::new(self.core.state.saved()))
    }

    fn write_call(
        &self,
        item_id: String,
        name: String,
        request: SavedGrpcRequest,
        expect: Option<SavedGrpcRequest>,
        expect_name: Option<String>,
        cx: &App,
    ) -> client::Call<CollectionItem> {
        let args = CollectionsSaveGrpcRequestArgs {
            item_id,
            name,
            request,
            expect,
            expect_name,
        };
        client::call(COLLECTIONS_SERVICE_SAVE_GRPC_REQUEST, (args,), cx)
    }
}

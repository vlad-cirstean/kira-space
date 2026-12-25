//! The schema a request reads (reflection or proto files) and the Schema pane over it.

use kira_ui::KiraStyle as _;
use kira_ui::ScrollThumbs as _;
use kira_ui::Space;
use kira_ui::controls::close_button;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    div, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::query::matches_query;
use kira_core::clock::Clock;
use kira_core::ids::new_op_uuid;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_i18n::messages::catalog::{common, shared, studio};
use kira_query::client::{self, CallError};
use kira_studio::api::dynamic::generate;
use kira_studio::api::grpc::{DescriptorMode, GrpcState, RequestPane, TlsMode};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, empty_state,
};
use kira_ui::forms::{ToggleVariant, form_input, search_field, sync_placeholder};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::colours;
use kira_wire::bridge::{
    ENVIRONMENTS_SERVICE_EFFECTIVE, EnvironmentsEffectiveArgs, FileFilter, GRPC_SERVICE_DESCRIBE,
    GrpcDescribeArgs,
};
use kira_wire::grpcclient::{MetaPair, Method, Schema as Described, Service};

use super::call::{fill, tls_of};
use super::view::GrpcView;
use crate::http::segmented;
use crate::request::{RequestView as _, VarScope, pressed};
use kira_core::view::query_state::{QueryVariant, query_failed, query_state};

const SETTLE: Duration = Duration::from_millis(150);

/// What the fetched schema depends on.
#[derive(Clone, PartialEq, Eq)]
struct SourceKey {
    mode: DescriptorMode,
    proto_path: String,
    import_paths: Vec<String>,
    target: String,
    tls: (TlsMode, String, String),
    metadata: Vec<(String, String)>,
    scope: (String, String),
}

#[derive(Default)]
pub(super) struct Schema {
    pub(super) held: Option<Described>,
    pub(super) loading: bool,
    error: Option<CallError>,
    key: Option<SourceKey>,
    debounce: Option<Debounce<GrpcView>>,
    /// The fetch under way, cancelled when another replaces it.
    pub(super) op: Option<String>,
    task: Option<Task<()>>,
}

pub(super) struct SchemaInputs {
    target: Entity<InputState>,
    proto_path: Entity<InputState>,
    import_path: Entity<InputState>,
    filter: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl SchemaInputs {
    pub(super) fn new(window: &mut Window, cx: &mut Context<GrpcView>) -> Self {
        let input = |placeholder, window: &mut Window, cx: &mut Context<GrpcView>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(t(cx, placeholder, &[])))
        };
        let target = input(studio::GRPC_TARGET_EXAMPLE, window, cx);
        let proto_path = input(studio::GRPC_SCHEMA_NO_PROTO_PLACEHOLDER, window, cx);
        let import_path = input(studio::GRPC_SCHEMA_ADD_IMPORT_PATH_PLACEHOLDER, window, cx);
        let filter = input(studio::GRPC_SCHEMA_FILTER_PLACEHOLDER, window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&target, window, |view, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    view.change(window, cx, |state| state.target = text);
                }
            }),
            cx.subscribe_in(&import_path, window, |view, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.add_import_path(window, cx);
                }
            }),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            target,
            proto_path,
            import_path,
            filter,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn sync(&self, state: &GrpcState, window: &mut Window, cx: &mut Context<GrpcView>) {
        for (input, want) in [
            (&self.target, &state.target),
            (&self.proto_path, &state.proto_path),
        ] {
            if input.read(cx).value() != want.as_str() {
                let want = want.clone();
                input.update(cx, |input, cx| input.set_value(want, window, cx));
            }
        }
    }
}

fn metadata_pairs(rows: &[MetaPair]) -> Vec<(String, String)> {
    rows.iter()
        .map(|r| (r.name.clone(), r.value.clone()))
        .collect()
}

impl GrpcView {
    fn source_key(&self, cx: &gpui::App) -> Option<SourceKey> {
        let state = &self.core.state;
        // A saved request's collection decides its variables.
        if state.item_id.is_some() && self.collection(cx).is_none() {
            return None;
        }
        let proto = state.descriptor_mode == DescriptorMode::Proto;
        let source = if proto {
            &state.proto_path
        } else {
            &state.target
        };
        if source.trim().is_empty() {
            return None;
        }
        let mut key = SourceKey {
            mode: state.descriptor_mode,
            proto_path: String::new(),
            import_paths: Vec::new(),
            target: String::new(),
            tls: (TlsMode::Tls, String::new(), String::new()),
            metadata: Vec::new(),
            scope: Default::default(),
        };
        if proto {
            key.proto_path.clone_from(&state.proto_path);
            key.import_paths.clone_from(&state.import_paths);
        } else {
            key.target.clone_from(&state.target);
            key.tls = (
                state.tls_mode,
                state.ca_file.clone(),
                state.server_name.clone(),
            );
            key.metadata = metadata_pairs(&state.wire_metadata());
            key.scope = (self.collection_id(cx), self.display_environment(cx));
        }
        Some(key)
    }

    /// Fetches the schema once its source settles.
    pub(super) fn follow_schema(&mut self, cx: &mut Context<Self>) {
        let key = self.source_key(cx);
        if self.schema.key == key {
            return;
        }
        self.schema.key = key;
        self.schema.held = None;
        self.schema.error = None;
        self.drop_fetch(cx);
        if self.schema.key.is_some() {
            self.schema.loading = true;
            self.schema
                .debounce
                .get_or_insert_with(|| Debounce::new(SETTLE))
                .call(cx, |view, cx| view.fetch_schema(false, cx));
        }
        cx.notify();
    }

    fn drop_fetch(&mut self, cx: &mut Context<Self>) {
        if let Some(op) = self.schema.op.take() {
            kira_studio::data::cancel(&op, cx);
        }
        self.schema.task = None;
        self.schema.loading = false;
    }

    fn fetch_schema(&mut self, reload: bool, cx: &mut Context<Self>) {
        let Some(key) = self.schema.key.clone() else {
            return;
        };
        self.drop_fetch(cx);
        self.schema.loading = true;
        let collection_id = self.collection_id(cx);
        let environment_id = self.send_environment(&collection_id, cx);
        let rows = (key.mode == DescriptorMode::Reflection).then(|| {
            let args = EnvironmentsEffectiveArgs {
                environment_id: environment_id.clone(),
                collection_id: collection_id.clone(),
            };
            client::call(ENVIRONMENTS_SERVICE_EFFECTIVE, (args,), cx)
        });
        let op_id = new_op_uuid();
        self.schema.op = Some(op_id.clone());
        let mut args = GrpcDescribeArgs {
            descriptor_mode: key.mode.name().to_owned(),
            target: key.target,
            tls: tls_of(key.tls.0, &key.tls.1, &key.tls.2),
            metadata: key
                .metadata
                .into_iter()
                .map(|(name, value)| MetaPair { name, value })
                .collect(),
            proto_path: key.proto_path,
            import_paths: key.import_paths,
            collection_id,
            environment_id,
            reload,
            op_id,
        };
        self.schema.task = Some(cx.spawn(async move |this, cx| {
            let rows = match rows {
                Some(call) => Some(call.wait().await),
                None => None,
            };
            let Ok(Some(call)) = this.update(cx, |view, cx| {
                if let Some(rows) = rows {
                    // Without the variables the call would carry literal placeholders.
                    let rows = match rows {
                        Ok(rows) => rows,
                        Err(error) => {
                            view.schema.loading = false;
                            view.schema.op = None;
                            view.schema.error = Some(error);
                            cx.notify();
                            return None;
                        }
                    };
                    let mut scope = VarScope::default();
                    scope.set(&rows);
                    let now = Clock::now(cx).as_second();
                    let mut dynamic = |name: &str| generate(name, now);
                    args.target = fill(&args.target, &scope.values, &mut dynamic);
                    for pair in &mut args.metadata {
                        pair.name = fill(&pair.name, &scope.values, &mut dynamic);
                        pair.value = fill(&pair.value, &scope.values, &mut dynamic);
                    }
                }
                Some(client::call(GRPC_SERVICE_DESCRIBE, (args,), cx))
            }) else {
                return;
            };
            let answer = call.wait().await;
            this.update(cx, |view, cx| {
                view.schema.loading = false;
                view.schema.op = None;
                match answer {
                    Ok(described) => {
                        view.schema.held = Some(described);
                        view.schema.error = None;
                    }
                    Err(error) => view.schema.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn reload_schema(&mut self, cx: &mut Context<Self>) {
        self.fetch_schema(true, cx);
    }

    pub(super) fn select_method(
        &mut self,
        service: String,
        method: String,
        template: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(window, cx, |state| {
            state.service = service;
            state.method = method;
            state.message = template;
            state.request_pane = RequestPane::Message;
        });
    }

    fn add_import_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self
            .schema_inputs
            .import_path
            .read(cx)
            .value()
            .trim()
            .to_owned();
        if path.is_empty() {
            return;
        }
        self.schema_inputs
            .import_path
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.change(window, cx, |state| state.import_paths.push(path));
    }

    fn choose_proto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = t(cx, studio::GRPC_SCHEMA_CHOOSE_PROTO_TITLE, &[]);
        let filters = vec![FileFilter {
            name: t(cx, studio::GRPC_SCHEMA_PROTO_FILTER_LABEL, &[]),
            extensions: vec!["proto".into()],
        }];
        self.choose_file(title, filters, window, cx, |view, file, window, cx| {
            view.change(window, cx, |state| state.proto_path = file.path);
        });
    }

    fn source_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let example = t(cx, studio::GRPC_TARGET_EXAMPLE, &[]).into();
        sync_placeholder(&self.schema_inputs.target, example, window, cx);
        let proto = self.core.state.descriptor_mode == DescriptorMode::Proto;
        let view = cx.weak_entity();
        let toggle = segmented(
            "grpc-source-toggle",
            "grpc-source",
            vec![
                (
                    "reflection",
                    t(cx, studio::GRPC_SCHEMA_SOURCE_REFLECTION_OPTION, &[]),
                ),
                ("proto", t(cx, studio::GRPC_SCHEMA_SOURCE_PROTO_OPTION, &[])),
            ],
            if proto { "proto" } else { "reflection" },
            ToggleVariant::Outline,
            move |value, window, cx| {
                let mode = if value == "proto" {
                    DescriptorMode::Proto
                } else {
                    DescriptorMode::Reflection
                };
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.descriptor_mode = mode);
                })
                .ok();
            },
        );
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_by(Space::S2)
            .pad_x(Space::S3)
            .pad_y(Space::S1)
            .child(toggle);
        if proto {
            let view = cx.weak_entity();
            bar = bar
                .child(div().flex_1().min_w_0().child(
                    form_input("grpc-proto-path", &self.schema_inputs.proto_path).readonly(true),
                ))
                .child(
                    action_button("grpc-choose-proto")
                        .icon("folder-opened")
                        .label(t(cx, common::ACTION_CHOOSE_LABEL, &[]))
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .on_press(move |window, cx| {
                            view.update(cx, |view, cx| view.choose_proto(window, cx))
                                .ok();
                        }),
                );
        } else {
            bar = bar.child(div().flex_1().min_w_0().child(
                form_input("grpc-schema-target", &self.schema_inputs.target).label(t(
                    cx,
                    studio::GRPC_TARGET_LABEL,
                    &[],
                )),
            ));
        }
        let view = cx.weak_entity();
        bar.child(
            action_button("grpc-schema-reload")
                .icon("refresh")
                .label(t(cx, common::ACTION_REFRESH_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .pending(self.schema.loading)
                .on_press(move |_, cx| {
                    view.update(cx, |view, cx| view.reload_schema(cx)).ok();
                }),
        )
        .into_any_element()
    }

    fn import_paths(&self, cx: &mut Context<Self>) -> AnyElement {
        let subtle = colours::FG_SUBTLE.hsla();
        let mut list = div().flex().flex_col();
        for (i, path) in self.core.state.import_paths.iter().enumerate() {
            let view = cx.weak_entity();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(text(path.clone())),
                    )
                    .child(
                        close_button(
                            format!("grpc-import-path-{i}"),
                            t(cx, common::ACTION_REMOVE_LABEL, &[]),
                        )
                        .on_press(move |window, cx| {
                            view.update(cx, |view, cx| {
                                view.change(window, cx, |state| {
                                    if i < state.import_paths.len() {
                                        state.import_paths.remove(i);
                                    }
                                });
                            })
                            .ok();
                        }),
                    ),
            );
        }
        if self.core.state.import_paths.is_empty() {
            let none = t(cx, studio::GRPC_SCHEMA_NO_IMPORT_PATHS_EMPTY, &[]);
            list = list.child(div().text_color(subtle).child(text(none)));
        }
        let view = cx.weak_entity();
        let add = action_button("grpc-add-import-path")
            .icon("add")
            .label(t(cx, common::ACTION_ADD_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.add_import_path(window, cx))
                    .ok();
            });
        mark(
            "grpc-import-paths",
            div()
                .flex()
                .flex_col()
                .flex_none()
                .pad_x(Space::S3)
                .child(div().text_color(subtle).child(text(t(
                    cx,
                    studio::GRPC_SCHEMA_IMPORT_PATHS_LABEL,
                    &[],
                ))))
                .child(
                    div()
                        .id("grpc-import-path-list")
                        .max_h(px(128.0))
                        .overflow_y_scroll()
                        .child(list)
                        .thumbs(),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_by(Space::S2)
                        .child(div().flex_1().min_w_0().child(form_input(
                            "grpc-new-import-path",
                            &self.schema_inputs.import_path,
                        )))
                        .child(add),
                ),
        )
        .into_any_element()
    }

    fn method_row(&self, service: &Service, method: &Method, cx: &mut Context<Self>) -> AnyElement {
        let selected =
            self.core.state.service == service.full_name && self.core.state.method == method.name;
        let (label, variant) = if method.server_streaming || method.client_streaming {
            (shared::GRPC_STREAMING_STREAM_LABEL, BadgeVariant::Ok)
        } else {
            (shared::GRPC_STREAMING_UNARY_LABEL, BadgeVariant::Info)
        };
        let view = cx.weak_entity();
        let (service_name, name, template) = (
            service.full_name.clone(),
            method.name.clone(),
            method.request_template.clone(),
        );
        let mut row = div()
            .id(gpui::SharedString::from(format!(
                "grpc-method-{}-{}",
                service.full_name, method.name
            )))
            .flex()
            .items_center()
            .justify_between()
            .pad_x(Space::S2)
            .cursor_pointer()
            .child(mark(
                "grpc-method-name",
                div().child(text(method.name.clone())),
            ))
            .child(
                badge("grpc-method-streaming-badge")
                    .label(t(cx, label, &[]))
                    .variant(variant),
            )
            .on_click(move |_, window, cx| {
                view.update(cx, |view, cx| {
                    view.select_method(
                        service_name.clone(),
                        name.clone(),
                        template.clone(),
                        window,
                        cx,
                    );
                })
                .ok();
            });
        if selected {
            row = row.bg(colours::SELECT.hsla());
        }
        mark("grpc-method-row", row)
            .data("selected", if selected { "true" } else { "false" })
            .into_any_element()
    }

    fn service_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.schema_inputs.filter.read(cx).value().trim().to_owned();
        let services = self
            .schema
            .held
            .as_ref()
            .map_or(&[][..], |s| &s.services[..]);
        let mut rows: Vec<AnyElement> = Vec::new();
        for service in services {
            let whole = matches_query(&service.name, &query);
            let methods: Vec<&Method> = service
                .methods
                .iter()
                .filter(|m| whole || matches_query(&m.name, &query))
                .collect();
            if methods.is_empty() {
                continue;
            }
            rows.push(
                mark(
                    "grpc-service-name",
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(service.name.clone())),
                )
                .into_any_element(),
            );
            for method in methods {
                rows.push(self.method_row(service, method, cx));
            }
        }
        if rows.is_empty() {
            if !services.is_empty() && !query.is_empty() {
                let empty = empty_state(t(cx, common::STATE_NO_MATCHES_EMPTY, &[])).icon("search");
                rows.push(mark("grpc-schema-filter-empty", div().child(empty)).into_any_element());
            } else if !self.schema.loading {
                rows.push(
                    empty_state(t(cx, studio::GRPC_SCHEMA_CHOOSE_SOURCE_EMPTY, &[]))
                        .icon("symbol-interface")
                        .into_any_element(),
                );
            }
        }
        mark(
            "grpc-service-list",
            div()
                .id("grpc-service-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pad_x(Space::S3)
                .children(rows)
                .thumbs(),
        )
        .into_any_element()
    }

    pub(super) fn schema_pane(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.source_bar(window, cx));
        if self.core.state.descriptor_mode == DescriptorMode::Proto {
            column = column.child(self.import_paths(cx));
        }
        if let Some(error) = &self.schema.error {
            let reload = pressed(cx.weak_entity(), |view: &mut Self, _, cx| {
                view.reload_schema(cx);
            });
            column = column.child(
                query_state(QueryVariant::Inline, query_failed(error, reload), cx)
                    .error_testid("grpc-schema-error")
                    .element(),
            );
        }
        if self
            .schema
            .held
            .as_ref()
            .is_some_and(|s| !s.services.is_empty())
        {
            column = column.child(div().flex_none().pad(Space::S2).child(search_field(
                "grpc-schema-filter",
                &self.schema_inputs.filter,
                t(cx, studio::GRPC_SCHEMA_FILTER_PLACEHOLDER, &[]),
                t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
            )));
        }
        column = column.child(self.service_list(cx));
        mark("grpc-schema-browser", column).into_any_element()
    }
}

//! The request side of the view: header, toolbars, the panes and the split.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::run_state::run_state;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::grpc::{RequestPane, TlsMode};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, DATA_FONT, action_button, alert};
use kira_ui::forms::ToggleVariant;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::colours;

use super::view::GrpcView;
use crate::http::segmented;
use crate::request::{
    FindHost as _, Frame, Head, RequestChrome as _, RequestView as _, Side, chip_box,
    picker_trigger, plain_bar, pressed, tool_button,
};

fn pane_value(pane: RequestPane) -> &'static str {
    match pane {
        RequestPane::Message => "message",
        RequestPane::Metadata => "metadata",
        RequestPane::Schema => "schema",
    }
}

impl GrpcView {
    /// The chords of the focused view.
    fn register(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.register_keys(
            &[
                (ShortcutId::ViewRun, |view, _, cx| view.call(cx)),
                (ShortcutId::ViewRefresh, |view, _, cx| view.call(cx)),
                (ShortcutId::ViewFormat, Self::beautify),
                (ShortcutId::FormSave, Self::save),
                (ShortcutId::ViewFind, |view, window, cx| {
                    view.toggle_find(Side::Response, window, cx);
                }),
            ],
            window,
            cx,
        );
    }

    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.core.state;
        let chip = (!state.service.is_empty() && !state.method.is_empty()).then(|| {
            mark(
                "grpc-method-chip",
                chip_box()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(format!("{}/{}", state.service, state.method))),
            )
            .font_data()
            .into_any_element()
        });
        let missing = self.unresolved_names();
        let unresolved = (!missing.is_empty()).then(|| {
            let refs: Vec<_> = missing.iter().collect();
            (missing.len(), crate::http::unresolved_hint(&refs, cx))
        });
        let parts = Head {
            prefix: "grpc",
            glyph: "symbol-interface",
            chip,
            unresolved,
            save: Self::save,
        };
        self.head_row(parts, cx)
    }

    fn method_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let services = self
            .schema
            .held
            .as_ref()
            .map_or(&[][..], |s| &s.services[..]);
        let rows = services
            .iter()
            .flat_map(|service| service.methods.iter().map(move |m| (service, m)))
            .map(|(service, method)| {
                let value = format!("{}/{}", service.full_name, method.name);
                let label = if method.server_streaming || method.client_streaming {
                    format!("{value} (stream)")
                } else {
                    value.clone()
                };
                let picked = (
                    service.full_name.clone(),
                    method.name.clone(),
                    method.request_template.clone(),
                );
                let testid = format!("grpc-method-option-{value}");
                let run = move |view: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    let (service, method, template) = picked.clone();
                    view.select_method(service, method, template, window, cx);
                };
                self.choice(value, testid, label, run, cx)
            })
            .collect();
        vec![MenuItem::Radio {
            id: "method".into(),
            value: Some(format!("{}/{}", self.core.state.service, self.core.state.method).into()),
            items: rows,
        }]
    }

    fn method_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.core.state;
        let label = if state.service.is_empty() || state.method.is_empty() {
            t(cx, studio::GRPC_METHOD_CHOOSE_PLACEHOLDER, &[])
        } else {
            format!("{}/{}", state.service, state.method)
        };
        let none = self
            .schema
            .held
            .as_ref()
            .is_none_or(|s| s.services.iter().all(|s| s.methods.is_empty()));
        picker_trigger("grpc-method-select", div().child(text(label)))
            .name(t(cx, studio::GRPC_METHOD_LABEL, &[]))
            .disabled(none)
            .data("value", format!("{}/{}", state.service, state.method))
            .on_press(Self::opens_menu(cx.weak_entity(), Self::method_menu, None))
            .into_any_element()
    }

    fn call_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.run.running;
        let [refresh, stop] = Self::run_buttons(
            ("grpc-request-refresh", "grpc-request-stop"),
            running,
            |view, _, cx| view.call(cx),
            |view, _, cx| view.stop(cx),
            cx,
        );
        let tls = if self.core.state.tls_mode == TlsMode::Tls {
            "tls"
        } else {
            "plaintext"
        };
        let toggle_view = cx.weak_entity();
        let tls_toggle = segmented(
            "grpc-tls-toggle",
            "grpc-tls",
            vec![
                ("tls", t(cx, studio::COMMON_TLS_LABEL, &[])),
                ("plaintext", t(cx, studio::GRPC_TLS_PLAINTEXT_OPTION, &[])),
            ],
            tls,
            ToggleVariant::Outline,
            move |value, window, cx| {
                let mode = if value == "plaintext" {
                    TlsMode::Plaintext
                } else {
                    TlsMode::Tls
                };
                toggle_view
                    .update(cx, |view, cx| {
                        view.change(window, cx, |state| state.tls_mode = mode);
                    })
                    .ok();
            },
        );
        let resolved = self.chosen_method().is_some();
        let mut call = action_button("grpc-call")
            .icon("play")
            .label(t(cx, studio::GRPC_CALL_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::Kira)
            .pending(running)
            .disabled(!resolved)
            .on_press(pressed(cx.weak_entity(), |view: &mut Self, _, cx| {
                view.call(cx)
            }));
        let waiting = !running && !resolved && !self.core.state.method.is_empty();
        let tip = if waiting {
            studio::GRPC_CALL_WAITING_SCHEMA_TOOLTIP
        } else {
            studio::GRPC_CALL_LABEL
        };
        call = call.tooltip(tooltip_card(t(cx, tip, &[])).shortcut(chord(ShortcutId::ViewRun, cx)));
        plain_bar()
            .child(refresh)
            .child(stop)
            .child(
                div().flex_1().min_w_0().child(mark(
                    "grpc-target-field",
                    div()
                        .font_family(DATA_FONT)
                        .child(self.target_field.clone()),
                )),
            )
            .child(tls_toggle)
            .child(div().flex_1().min_w_0().child(self.method_picker(cx)))
            .child(call)
            // The web's `ml-auto` spacer: it takes a gap of its own.
            .child(div())
            .child({
                let core = &mut self.core;
                run_state(&core.tab_id, &core.tr, &mut core.tick, cx)
            })
            .child(self.incognito_button("grpc-incognito-toggle", cx))
            .into_any_element()
    }

    fn pane_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.core.state;
        let enabled = state.wire_metadata().len();
        let metadata = t(cx, studio::GRPC_PANE_METADATA_OPTION, &[]);
        let metadata = if enabled == 0 {
            metadata
        } else {
            format!("{metadata} {enabled}")
        };
        let items = vec![
            ("message", t(cx, common::MESSAGE_LABEL, &[])),
            ("metadata", metadata),
            ("schema", t(cx, studio::COMMON_NODE_KIND_SCHEMA_LABEL, &[])),
        ];
        let view = cx.weak_entity();
        let toggle = segmented(
            "grpc-request-pane-toggle",
            "grpc-request-pane",
            items,
            pane_value(state.request_pane),
            ToggleVariant::Default,
            move |value, window, cx| {
                let pane = match value {
                    "metadata" => RequestPane::Metadata,
                    "schema" => RequestPane::Schema,
                    _ => RequestPane::Message,
                };
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.request_pane = pane);
                })
                .ok();
            },
        );
        let mut bar = plain_bar().child(toggle);
        if state.request_pane == RequestPane::Message {
            let view = cx.weak_entity();
            bar = bar.child(
                tool_button(
                    "grpc-beautify",
                    "expand-all",
                    t(cx, studio::API_COMMON_BEAUTIFY_LABEL, &[]),
                )
                .on_press(pressed(view, Self::beautify)),
            );
        }
        if state.request_pane == RequestPane::Metadata {
            let ids = ("grpc-field-filter-toggle", "grpc-field-descriptions-toggle");
            bar = bar.children(self.field_buttons(ids, cx));
        }
        self.end_pane_bar(bar, "grpc-variables-overview-toggle", cx)
    }

    fn request_pane(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut pane = div().flex().flex_col().size_full().min_h_0();
        match self.core.state.request_pane {
            RequestPane::Message => {
                if let Some(error) = self.beautify_error.clone() {
                    pane = pane.child(mark(
                        "grpc-beautify-error",
                        div().child(alert(AlertVariant::Error).child(text(error))),
                    ));
                }
                pane = pane.child(mark(
                    "grpc-message-editor",
                    div().flex_1().min_h_0().child(self.message.clone()),
                ));
            }
            RequestPane::Metadata => {
                if self.core.filter_open {
                    pane = pane.child(self.filter_box("grpc-field-filter", cx));
                }
                // The table scrolls itself, so a new row can bring itself into view.
                pane = pane.child(div().flex_1().min_h_0().child(self.metadata.clone()));
            }
            RequestPane::Schema => {
                pane = pane.child(self.schema_pane(window, cx));
            }
        }
        mark("grpc-request-pane", pane).into_any_element()
    }
}

impl Render for GrpcView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.register(window, cx);
        let parts = Frame {
            testid: "grpc-request-view",
            response_slot: "grpc-response-pane-slot",
            error: "grpc-request-error",
            find: None,
            request: self.request_pane(window, cx),
            response: self.response_pane(cx).into_any_element(),
            head: self.head(cx),
            toolbar: self.call_bar(cx),
            pane_bar: self.pane_bar(cx),
        };
        self.request_frame(parts, window, cx)
    }
}

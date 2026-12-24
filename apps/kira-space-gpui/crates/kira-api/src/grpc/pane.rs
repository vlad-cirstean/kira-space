//! The request side of the view: header, toolbars, the panes and the split.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_core::commands::Commands;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::shortcuts::{Scope, ShortcutId};
use kira_core::text::t;
use kira_core::view::overlays::open_menu;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::grpc::{RequestPane, TlsMode};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::search_field;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::{colours, lengths};

use super::view::GrpcView;
use crate::http::segmented;
use crate::request::{
    FindHost as _, Head, RequestView as _, VarPopover as _, bar_row, is_private, pressed,
    set_private,
};

const PANE_HEIGHT: f32 = 260.0;
const PANE_RANGE: (f32, f32) = (120.0, 800.0);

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
        let key = |id, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = cx.entity().downgrade();
            Commands::register(
                window,
                id,
                move |window, cx| {
                    view.update(cx, |view, cx| run(view, window, cx)).ok();
                },
                cx,
            )
        };
        self.keys = vec![
            key(ShortcutId::ViewRun, |view, _, cx| view.call(cx)),
            key(ShortcutId::ViewRefresh, |view, _, cx| view.call(cx)),
            key(ShortcutId::ViewFormat, Self::beautify),
            key(ShortcutId::FormSave, Self::save),
            key(ShortcutId::ViewFind, Self::toggle_find),
        ];
    }

    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.state;
        let chip = (!state.service.is_empty() && !state.method.is_empty()).then(|| {
            mark(
                "grpc-method-chip",
                div()
                    .flex_none()
                    .text_scale(kira_ui::style::TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(format!("{}/{}", state.service, state.method))),
            )
            .into_any_element()
        });
        let missing = self.unresolved_names();
        let unresolved = (!missing.is_empty()).then(|| {
            let refs: Vec<_> = missing.iter().collect();
            (missing.len(), crate::http::unresolved_hint(&refs, cx))
        });
        let save_off = is_private(&self.tab_id)
            || self.loading_saved(cx)
            || (self.bound(cx) && !self.dirty(cx));
        let parts = Head {
            prefix: "grpc",
            glyph: "symbol-interface",
            title: self.title(cx),
            chip,
            dirty: self.dirty(cx),
            unresolved,
            save_off,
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
                let (view, handle) = (cx.weak_entity(), self.window);
                let picked = (
                    service.full_name.clone(),
                    method.name.clone(),
                    method.request_template.clone(),
                );
                RadioRow::Option(Box::new(RadioOption {
                    entry: Entry {
                        id: value.clone().into(),
                        test_id: Some(format!("grpc-method-option-{value}").into()),
                        label: label.into(),
                        ..Entry::default()
                    },
                    value: Some(value.into()),
                    rerun: false,
                    run: Rc::new(move |cx: &mut App| {
                        let (view, picked) = (view.clone(), picked.clone());
                        cx.defer(move |cx| {
                            handle
                                .update(cx, |_, window, cx| {
                                    view.update(cx, |view, cx| {
                                        let (service, method, template) = picked;
                                        view.select_method(service, method, template, window, cx);
                                    })
                                    .ok();
                                })
                                .ok();
                        });
                    }),
                }))
            })
            .collect();
        vec![MenuItem::Radio {
            id: "method".into(),
            value: Some(format!("{}/{}", self.state.service, self.state.method).into()),
            items: rows,
        }]
    }

    fn method_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.state;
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
        let view = cx.weak_entity();
        action_button("grpc-method-select")
            .content(div().min_w_0().truncate().child(text(label)))
            .name(t(cx, studio::GRPC_METHOD_LABEL, &[]))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .disabled(none)
            .data("value", format!("{}/{}", state.service, state.method))
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                let Some(items) = view.update(cx, |view, cx| view.method_menu(cx)).ok() else {
                    return;
                };
                open_menu(window, at, items, cx);
            })
            .into_any_element()
    }

    fn toggle_incognito(&mut self, cx: &mut Context<Self>) {
        set_private(&self.tab_id, !is_private(&self.tab_id));
        self.environment_override = None;
        self.tabs.update(cx, |tabs, cx| tabs.save_now(cx));
        self.publish(cx);
        cx.notify();
    }

    fn call_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, icon: &'static str, label: String| {
            action_button(id)
                .icon(icon)
                .label(label.clone())
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .tooltip(tooltip_card(label))
        };
        let view = cx.weak_entity();
        let press = |run| pressed(view.clone(), run);
        let running = self.run.running;
        let tls = if self.state.tls_mode == TlsMode::Tls {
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
            window,
            cx,
        );
        let resolved = self.chosen_method().is_some();
        let mut call = action_button("grpc-call")
            .icon("play")
            .label(t(cx, studio::GRPC_CALL_LABEL, &[]))
            .variant(ButtonVariant::DialogPrimary)
            .size(ButtonSize::Kira)
            .pending(running)
            .disabled(!resolved)
            .on_press(press(|view, _, cx| view.call(cx)));
        if !resolved && !self.state.method.is_empty() {
            let tip = t(cx, studio::GRPC_CALL_WAITING_SCHEMA_TOOLTIP, &[]);
            call = call.tooltip(tooltip_card(tip));
        }
        let incognito = is_private(&self.tab_id);
        let tip = if incognito {
            studio::API_COMMON_INCOGNITO_OFF_TOOLTIP
        } else {
            studio::API_COMMON_INCOGNITO_ON_TOOLTIP
        };
        bar_row()
            .child(
                button(
                    "grpc-request-refresh",
                    "refresh",
                    t(cx, common::ACTION_REFRESH_LABEL, &[]),
                )
                .on_press(press(|view, _, cx| view.call(cx))),
            )
            .child(
                button(
                    "grpc-request-stop",
                    "debug-stop",
                    t(cx, common::ACTION_STOP_LABEL, &[]),
                )
                .disabled(!running)
                .on_press(press(|view, _, cx| view.stop(cx))),
            )
            .child(div().flex_1().min_w_0().child(mark(
                "grpc-target-field",
                div().child(self.target_field.clone()),
            )))
            .child(tls_toggle)
            .child(div().flex_1().min_w_0().child(self.method_picker(cx)))
            .child(call)
            .child(
                button("grpc-incognito-toggle", "eye-closed", t(cx, tip, &[]))
                    .name(t(cx, studio::TABS_INCOGNITO_LABEL, &[]))
                    .pressed(incognito)
                    .on_press(press(|view, _, cx| view.toggle_incognito(cx))),
            )
            .into_any_element()
    }

    fn pane_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.state;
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
            window,
            cx,
        );
        let button = |id: &'static str, icon: &'static str, label: String, on: bool| {
            action_button(id)
                .icon(icon)
                .label(label.clone())
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .pressed(on)
                .tooltip(tooltip_card(label))
        };
        let mut bar = bar_row().child(toggle);
        if state.request_pane == RequestPane::Message {
            let view = cx.weak_entity();
            bar = bar.child(
                action_button("grpc-beautify")
                    .icon("symbol-namespace")
                    .label(t(cx, studio::API_COMMON_BEAUTIFY_LABEL, &[]))
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .on_press(pressed(view, Self::beautify)),
            );
        }
        if state.request_pane == RequestPane::Metadata {
            let view = cx.weak_entity();
            let filter = t(cx, common::ACTION_FILTER_LABEL, &[]);
            bar = bar.child(
                button(
                    "grpc-field-filter-toggle",
                    "search",
                    filter,
                    self.filter_open,
                )
                .on_press(pressed(view, Self::toggle_filter)),
            );
            let tip = if state.field_descriptions {
                studio::API_COMMON_DESCRIPTIONS_HIDE_TOOLTIP
            } else {
                studio::API_COMMON_DESCRIPTIONS_SHOW_TOOLTIP
            };
            let view = cx.weak_entity();
            bar = bar.child(
                button(
                    "grpc-field-descriptions-toggle",
                    "note",
                    t(cx, tip, &[]),
                    state.field_descriptions,
                )
                .name(t(cx, studio::API_COMMON_DESCRIPTIONS_ARIA, &[]))
                .on_press(pressed(view, |view: &mut Self, window, cx| {
                    view.change(window, cx, |state| {
                        state.field_descriptions = !state.field_descriptions;
                    });
                })),
            );
        }
        let view = cx.weak_entity();
        bar = bar.child(
            button(
                "grpc-variables-overview-toggle",
                "symbol-variable",
                t(cx, common::MODULE_VARIABLES_LABEL, &[]),
                self.popover.is_some(),
            )
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                view.update(cx, |view, cx| view.toggle_variables(at, cx))
                    .ok();
            }),
        );
        bar.child(div().flex_1())
            .child(self.environment_picker(cx))
            .into_any_element()
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter_open = !self.filter_open;
        if !self.filter_open {
            self.filter.update(cx, |f, cx| f.set_value("", window, cx));
            self.metadata
                .update(cx, |table, cx| table.set_filter("", cx));
        }
        cx.notify();
    }

    fn request_pane(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut pane = div().flex().flex_col().size_full().min_h_0();
        match self.state.request_pane {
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
                if self.filter_open {
                    pane = pane.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
                        "grpc-field-filter",
                        &self.filter,
                        t(cx, common::ACTION_FILTER_LABEL, &[]),
                        t(cx, common::ACTION_CLEAR_LABEL, &[]),
                    )));
                }
                pane = pane.child(
                    div()
                        .id("grpc-metadata-scroll")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .overflow_y_scroll()
                        .child(self.metadata.clone()),
                );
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
        let height = match self.state.request_pane_height {
            h if h > 0 => h as f32,
            _ => PANE_HEIGHT,
        };
        let top = self.request_pane(window, cx);
        let response = mark(
            "grpc-response-pane-slot",
            div()
                .size_full()
                .min_h_0()
                .child(self.response_pane(window, cx)),
        );
        let view = cx.weak_entity();
        let panes = split_panes(
            "request-splitter",
            Axis::Vertical,
            vec![
                SplitPane::new(top)
                    .size(height)
                    .range(PANE_RANGE.0, PANE_RANGE.1)
                    .fixed()
                    .divider_label(t(cx, studio::API_COMMON_RESIZE_REQUEST_ARIA, &[])),
                SplitPane::new(response),
            ],
        )
        .on_resize(move |sizes, window, cx| {
            let Some(top) = sizes.first().copied() else {
                return;
            };
            view.update(cx, |view, cx| {
                view.change(window, cx, |state| {
                    state.request_pane_height = top.round() as i64;
                });
            })
            .ok();
        });
        // A row measured at its narrowest would otherwise wrap a label letter by letter.
        let mut root = div()
            .whitespace_nowrap()
            .key_context(Scope::View.key_context().unwrap_or_default())
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(self.head(cx))
            .child(self.call_bar(window, cx))
            .child(self.pane_bar(window, cx))
            .children(self.error_strip("grpc-request-error"))
            .child(div().flex_1().min_h_0().child(panes));
        root = root.children(self.variables_popover(window, cx));
        mark("grpc-request-view", root)
    }
}

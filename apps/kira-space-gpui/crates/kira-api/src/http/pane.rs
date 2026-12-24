//! The request view's frame: head, toolbars, request pane and the splitter above the response.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Axis, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::commands::Commands;
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::shortcuts::{Scope, ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::hue::{band, hue};
use kira_core::view::overlays::open_menu;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio, workbench};
use kira_studio::api::HTTP_METHODS;
use kira_studio::api::request::{BodyMode, RequestPane};
use kira_studio::api::url;
use kira_studio::environments::{BINDING_ACTIVE, BINDING_OFF, active_environment};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, Tone, action_button, badge, status_dot,
};
use kira_ui::forms::{ToggleSize, ToggleSpec, ToggleVariant, search_field, toggle_button};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::{SplitPane, split_panes};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{icon, style::KiraStyle as _};

use super::view::HttpView;
use super::{is_private, set_private};
use kira_studio::api::request::HttpState;

const PANE_HEIGHT: f32 = 260.0;
const PANE_RANGE: (f32, f32) = (120.0, 800.0);

/// A toolbar row, wrapping when narrow.
fn row() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(lengths::S_3))
        .px(px(lengths::S_3))
        .h(px(lengths::BAR_H))
        .border_b_1()
        .border_color(colours::BORDER.hsla())
}

impl HttpView {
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
            key(ShortcutId::ViewRun, |view, _, cx| view.send(cx)),
            key(ShortcutId::ViewRefresh, |view, _, cx| view.send(cx)),
            key(ShortcutId::FormSave, Self::save),
            key(ShortcutId::ApiCopyAsCurl, Self::copy_as_curl),
            key(ShortcutId::ApiEditRaw, Self::edit_raw),
            key(ShortcutId::ViewFind, Self::toggle_find),
        ];
    }

    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let tint = self.environment_colour(cx).and_then(|name| {
            let (rest, _) = band(&name)?;
            Some((hue(&name)?, rest, name))
        });
        let mut head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .h(px(lengths::BAR_H));
        let mut glyph = div().flex_none().child(icon("globe"));
        if let Some((colour, rest, _)) = &tint {
            head = head.bg(rest.hsla());
            glyph = glyph.text_color(colour.hsla());
        }
        let title = self.title(cx);
        head = head
            .child(glyph)
            .child(mark(
                "http-request-target",
                div().min_w_0().truncate().child(text(title)),
            ))
            .child(mark(
                "http-method-chip",
                div()
                    .flex_none()
                    .text_scale(kira_ui::style::TextSize::Sm)
                    .text_color(crate::row::method_colour(&self.state.method).hsla())
                    .child(text(self.state.method.clone())),
            ));
        if self.dirty(cx) {
            let label = t(cx, common::STATE_UNSAVED_CHANGES_STATUS, &[]);
            head = head.child(mark(
                "http-dirty",
                div().child(status_dot(Tone::Warn, false, Some(label.into()))),
            ));
        }
        let unresolved = self.unresolved_names();
        if !unresolved.is_empty() {
            let hint = self.unresolved_hint(cx);
            let count = [("count", Arg::from(unresolved.len() as i64))];
            let label = t(cx, common::UNRESOLVED_LABEL, &count);
            let view = cx.weak_entity();
            head = head.child(
                action_button("http-unresolved-chip")
                    .icon("warning")
                    .label(label)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .tone(Tone::Warn)
                    .tooltip(tooltip_card(hint))
                    .on_press(move |window, cx| {
                        let at = window.mouse_position();
                        view.update(cx, |view, cx| view.toggle_variables(at, cx))
                            .ok();
                    }),
            );
        }
        if is_private(&self.tab_id) {
            head = head.child(
                badge("http-incognito-chip")
                    .label(t(cx, studio::TABS_INCOGNITO_LABEL, &[]))
                    .variant(BadgeVariant::Info),
            );
        }
        let off = is_private(&self.tab_id)
            || self.loading_saved(cx)
            || (self.bound(cx) && !self.dirty(cx));
        let view = cx.weak_entity();
        let save = t(cx, common::ACTION_SAVE_LABEL, &[]);
        head = head.child(div().flex_1()).child(
            action_button("http-save")
                .icon("save")
                .label(save)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .disabled(off)
                .tooltip(
                    tooltip_card(t(cx, common::ACTION_SAVE_LABEL, &[]))
                        .shortcut(chord(ShortcutId::FormSave, cx)),
                )
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| view.save(window, cx)).ok();
                }),
        );
        let hue = tint.map_or_else(String::new, |(_, _, name)| name);
        mark("view-head", head).data("hue", hue).into_any_element()
    }

    fn send_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, icon: &'static str, label: String| {
            action_button(id)
                .icon(icon)
                .label(label.clone())
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::KiraIcon)
                .tooltip(tooltip_card(label))
        };
        let view = cx.entity().downgrade();
        let press = |run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| run(view, window, cx)).ok();
            }
        };
        let running = self.run.running;
        let mut bar = row()
            .child(
                button(
                    "http-request-refresh",
                    "refresh",
                    t(cx, common::ACTION_REFRESH_LABEL, &[]),
                )
                .on_press(press(|view, _, cx| view.send(cx))),
            )
            .child(
                button(
                    "http-request-stop",
                    "debug-stop",
                    t(cx, common::ACTION_STOP_LABEL, &[]),
                )
                .disabled(!running)
                .on_press(press(|view, _, cx| view.stop(cx))),
            )
            .child(self.method_picker(cx))
            .child(div().flex_1().min_w_0().child(self.url_field.clone()));
        let settings = kira_core::settings::SettingsStore::get(cx).api;
        if !self
            .state
            .settings
            .ssl_verify
            .unwrap_or(settings.ssl_verify)
        {
            let tip = t(cx, studio::HTTP_SSL_OFF_TOOLTIP, &[]);
            bar = bar.child(
                badge("http-ssl-verify-off-chip")
                    .label(tip)
                    .icon("unverified")
                    .variant(BadgeVariant::Warn),
            );
        }
        let send = t(cx, common::ACTION_SEND_LABEL, &[]);
        bar = bar.child(
            action_button("http-send")
                .icon("play")
                .label(send)
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::Kira)
                .pending(running)
                .on_press(press(|view, _, cx| view.send(cx))),
        );
        let incognito = is_private(&self.tab_id);
        let tip = if incognito {
            studio::API_COMMON_INCOGNITO_OFF_TOOLTIP
        } else {
            studio::API_COMMON_INCOGNITO_ON_TOOLTIP
        };
        bar.child(div().flex_1().max_w(px(lengths::S_3)))
            .child(
                button(
                    "http-copy-as-curl",
                    "terminal",
                    t(cx, studio::API_COPY_AS_CURL_TITLE, &[]),
                )
                .on_press(press(Self::copy_as_curl)),
            )
            .child(self.edit_raw_button(press(Self::edit_raw), cx))
            .child(
                button("http-incognito-toggle", "eye-closed", t(cx, tip, &[]))
                    .name(t(cx, studio::TABS_INCOGNITO_LABEL, &[]))
                    .pressed(incognito)
                    .on_press(press(|view, _, cx| view.toggle_incognito(cx))),
            )
            .into_any_element()
    }

    fn edit_raw_button(
        &self,
        press: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> impl gpui::IntoElement {
        let editable = crate::raw_text::editable(self.state.body_mode);
        let title = t(cx, studio::API_EDIT_RAW_TITLE, &[]);
        let tip = if editable {
            title.clone()
        } else {
            t(cx, studio::HTTP_EDIT_RAW_UNAVAILABLE_TOOLTIP, &[])
        };
        action_button("http-edit-raw")
            .icon("code")
            .name(title)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .disabled(!editable)
            .tooltip(tooltip_card(tip).shortcut(chord(ShortcutId::ApiEditRaw, cx)))
            .on_press(press)
    }

    fn toggle_incognito(&mut self, cx: &mut Context<Self>) {
        set_private(&self.tab_id, !is_private(&self.tab_id));
        self.environment_override = None;
        self.tabs.update(cx, |tabs, cx| tabs.save_now(cx));
        self.publish(cx);
        cx.notify();
    }

    fn pane_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.state;
        let counted = |label: String, count: String| {
            if count.is_empty() {
                label
            } else {
                format!("{label} {count}")
            }
        };
        let named = |names: &mut dyn Iterator<Item = bool>| match names.filter(|n| *n).count() {
            0 => String::new(),
            n => n.to_string(),
        };
        let params = url::parse_query(url::split(&state.url).1);
        let overrides = serde_json::to_value(&state.settings)
            .ok()
            .and_then(|v| {
                v.as_object()
                    .map(|o| o.values().filter(|v| !v.is_null()).count())
            })
            .unwrap_or_default();
        let body = match state.body_mode {
            BodyMode::None => String::new(),
            BodyMode::Raw => "(raw)".to_owned(),
            BodyMode::Code if state.code_language == "json" => "(JSON)".to_owned(),
            BodyMode::Code => "(code)".to_owned(),
            BodyMode::File => "(1 file)".to_owned(),
            BodyMode::Urlencoded => named(
                &mut state
                    .url_encoded
                    .iter()
                    .map(|r| r.enabled && !r.name.trim().is_empty()),
            ),
            BodyMode::Formdata => named(
                &mut state
                    .form_data
                    .iter()
                    .map(|r| r.enabled && !r.name.trim().is_empty()),
            ),
        };
        let items = vec![
            (
                "params",
                counted(
                    t(cx, studio::HTTP_PANE_PARAMS_LABEL, &[]),
                    named(&mut params.iter().map(|p| !p.name.is_empty())),
                ),
            ),
            (
                "headers",
                counted(
                    t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[]),
                    named(
                        &mut state
                            .headers
                            .iter()
                            .map(|r| r.enabled && !r.name.trim().is_empty()),
                    ),
                ),
            ),
            ("body", counted(t(cx, body_label(state), &[]), body)),
            (
                "settings",
                counted(
                    t(cx, common::MODULE_SETTINGS_LABEL, &[]),
                    if overrides == 0 {
                        String::new()
                    } else {
                        overrides.to_string()
                    },
                ),
            ),
        ];
        let shown = pane_value(state.request_pane);
        let view = cx.weak_entity();
        let toggle = segmented(
            "http-request-pane-toggle",
            "http-request-pane",
            items,
            shown,
            move |value, window, cx| {
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.request_pane = pane_of(value));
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
        let mut bar = row().child(toggle);
        if self.filterable() {
            let view = cx.weak_entity();
            let filter = t(cx, common::ACTION_FILTER_LABEL, &[]);
            bar = bar.child(
                button(
                    "http-field-filter-toggle",
                    "search",
                    filter,
                    self.filter_open,
                )
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| view.toggle_filter(window, cx))
                        .ok();
                }),
            );
            let tip = if state.field_descriptions {
                studio::API_COMMON_DESCRIPTIONS_HIDE_TOOLTIP
            } else {
                studio::API_COMMON_DESCRIPTIONS_SHOW_TOOLTIP
            };
            let view = cx.weak_entity();
            bar = bar.child(
                button(
                    "http-field-descriptions-toggle",
                    "note",
                    t(cx, tip, &[]),
                    state.field_descriptions,
                )
                .name(t(cx, studio::API_COMMON_DESCRIPTIONS_ARIA, &[]))
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| {
                        view.change(window, cx, |state| {
                            state.field_descriptions = !state.field_descriptions;
                        });
                    })
                    .ok();
                }),
            );
        }
        let view = cx.weak_entity();
        bar = bar.child(
            button(
                "http-variables-overview-toggle",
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

    fn filterable(&self) -> bool {
        match self.state.request_pane {
            RequestPane::Params | RequestPane::Headers => true,
            RequestPane::Body => matches!(
                self.state.body_mode,
                BodyMode::Urlencoded | BodyMode::Formdata
            ),
            RequestPane::Settings => false,
        }
    }

    fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter_open = !self.filter_open;
        if !self.filter_open {
            self.filter.update(cx, |f, cx| f.set_value("", window, cx));
            self.tables.set_filter("", cx);
        }
        cx.notify();
    }

    fn active_option(&self, cx: &App) -> String {
        match active_environment(self.environments(cx)) {
            Some(e) => t(
                cx,
                workbench::ENVIRONMENTS_PICKER_ACTIVE_OPTION,
                &[("name", e.name.as_str().into())],
            ),
            None => t(cx, workbench::ENVIRONMENTS_PICKER_NONE_ACTIVE_OPTION, &[]),
        }
    }

    fn method_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let method = self.state.method.clone();
        let colour = crate::row::method_colour(&method).hsla();
        let view = cx.weak_entity();
        action_button("http-method-select")
            .label(method.clone())
            .content(div().text_color(colour).child(text(method.clone())))
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .data("value", method)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                let Some(items) = view.update(cx, |view, cx| view.method_menu(cx)).ok() else {
                    return;
                };
                open_menu(window, at, items, cx);
            })
            .into_any_element()
    }

    fn method_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let rows = HTTP_METHODS
            .iter()
            .map(|method| {
                let (view, handle) = (cx.weak_entity(), self.window);
                RadioRow::Option(Box::new(RadioOption {
                    entry: Entry {
                        id: (*method).into(),
                        test_id: Some(format!("method-menu-item-{method}").into()),
                        label: (*method).into(),
                        ..Entry::default()
                    },
                    value: Some((*method).into()),
                    rerun: false,
                    run: Rc::new(move |cx: &mut App| {
                        let view = view.clone();
                        cx.defer(move |cx| {
                            handle
                                .update(cx, |_, window, cx| {
                                    view.update(cx, |view, cx| {
                                        view.change(window, cx, |state| {
                                            (*method).clone_into(&mut state.method);
                                        });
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
            value: Some(self.state.method.clone().into()),
            items: rows,
        }]
    }

    fn environment_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let binding = self.binding(cx);
        let shown = match binding.as_str() {
            BINDING_OFF => t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
            BINDING_ACTIVE => {
                let active = self.display_environment(cx);
                if active.is_empty() {
                    t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[])
                } else {
                    self.environment_label(&active, cx)
                }
            }
            stem => self.environment_label(stem, cx),
        };
        let view = cx.weak_entity();
        action_button("api-environment-select")
            .icon("server-environment")
            .label(shown)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .data("value", binding)
            .on_press(move |window, cx| {
                let at = window.mouse_position();
                let Some(items) = view.update(cx, |view, cx| view.environment_menu(cx)).ok() else {
                    return;
                };
                open_menu(window, at, items, cx);
            })
            .into_any_element()
    }

    fn environment_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.weak_entity();
        let choose = |view: &mut Self, binding: String, cx: &mut Context<Self>| {
            let (handle, weak) = (view.window, cx.weak_entity());
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        weak.update(cx, |view, cx| view.select_binding(binding, window, cx))
                            .ok();
                    })
                    .ok();
            });
        };
        let radio = |testid: &'static str, value: &str, label: &str, swatch| {
            crate::environments::radio(testid, value, label, swatch, &weak, choose)
        };
        let mut rows = vec![
            radio(
                "api-environment-option-off",
                BINDING_OFF,
                &t(cx, common::FIELD_NO_ENVIRONMENT_OPTION, &[]),
                None,
            ),
            radio(
                "api-environment-option-active",
                BINDING_ACTIVE,
                &self.active_option(cx),
                None,
            ),
        ];
        rows.extend(self.environments(cx).iter().map(|e| {
            radio(
                "api-environment-option",
                &e.id,
                &e.name,
                Some(e.color.clone()),
            )
        }));
        let mut items = crate::environments::radios("environment", Some(self.binding(cx)), rows);
        let window = self.window;
        let collection = self.collection_id(cx);
        items.push(MenuItem::Separator);
        items.push(MenuItem::Item {
            entry: Entry {
                id: "manage".into(),
                test_id: Some("api-environment-manage".into()),
                label: t(cx, workbench::ENVIRONMENTS_MANAGE_LABEL, &[]).into(),
                icon: Some("settings-gear".into()),
                ..Entry::default()
            },
            danger: false,
            shortcut: Some(ShortcutId::AppEnvironments),
            run: Rc::new(move |cx: &mut App| {
                let open = OpenEnvironments {
                    collection_id: Some(collection.clone()).filter(|c| !c.is_empty()),
                };
                Actions::run(open, window, cx);
            }),
        });
        items
    }

    fn request_pane(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.state.request_pane {
            RequestPane::Params => self.scrolled("http-params-scroll", &self.tables.params),
            RequestPane::Headers => self.scrolled("http-headers-scroll", &self.tables.headers),
            RequestPane::Body => self.body_pane(cx),
            RequestPane::Settings => div()
                .id("http-settings-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(self.settings_pane(window, cx))
                .into_any_element(),
        };
        let mut pane = div().flex().flex_col().size_full().min_h_0();
        if self.filter_open && self.filterable() {
            pane = pane.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
                "http-field-filter",
                &self.filter,
                t(cx, common::ACTION_FILTER_LABEL, &[]),
                t(cx, common::ACTION_CLEAR_LABEL, &[]),
            )));
        }
        mark("http-request-pane", pane.child(content)).into_any_element()
    }

    pub(super) fn scrolled<V: Render>(
        &self,
        id: &'static str,
        content: &gpui::Entity<V>,
    ) -> AnyElement {
        div()
            .id(id)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .child(content.clone())
            .into_any_element()
    }
}

fn pane_value(pane: RequestPane) -> &'static str {
    match pane {
        RequestPane::Params => "params",
        RequestPane::Headers => "headers",
        RequestPane::Body => "body",
        RequestPane::Settings => "settings",
    }
}

fn pane_of(value: &str) -> RequestPane {
    match value {
        "headers" => RequestPane::Headers,
        "body" => RequestPane::Body,
        "settings" => RequestPane::Settings,
        _ => RequestPane::Params,
    }
}

impl Render for HttpView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.register(window, cx);
        let height = match self.state.request_pane_height {
            h if h > 0 => h as f32,
            _ => PANE_HEIGHT,
        };
        let top = self.request_pane(window, cx);
        let response = mark(
            "http-response-pane-slot",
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
            .child(self.send_bar(cx))
            .child(self.pane_bar(window, cx))
            .children(self.error_strip(cx))
            .child(div().flex_1().min_h_0().child(panes));
        root = root.children(self.variables_popover(window, cx));
        mark("http-request-view", root)
    }
}

/// The body segment names what it sends when that is not a table.
fn body_label(state: &HttpState) -> kira_i18n::message::Message {
    match state.body_mode {
        BodyMode::Raw => studio::HTTP_PANE_BODY_RAW_LABEL,
        BodyMode::Code if state.code_language == "json" => studio::HTTP_PANE_BODY_JSON_LABEL,
        BodyMode::Code => studio::HTTP_PANE_BODY_CODE_LABEL,
        BodyMode::File if state.binary_file.is_some() => studio::HTTP_PANE_BODY_FILE_LABEL,
        _ => common::BODY_LABEL,
    }
}

/// A segmented switch whose items are `<prefix>-<value>`, under the group mark `group`.
pub(super) fn segmented(
    group: &'static str,
    prefix: &'static str,
    items: Vec<(&'static str, String)>,
    selected: &'static str,
    pick: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let pick = Rc::new(pick);
    let buttons: Vec<AnyElement> = items
        .into_iter()
        .map(|(value, label)| {
            let pick = pick.clone();
            toggle_button(
                ToggleSpec {
                    testid: format!("{prefix}-{value}").into(),
                    label: label.into(),
                    glyph: None,
                    pressed: value == selected,
                    variant: ToggleVariant::default(),
                    size: ToggleSize::default(),
                    on_press: Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                        pick(value, window, cx);
                    })),
                },
                window,
                cx,
            )
            .into_any_element()
        })
        .collect();
    mark(group, div().flex().items_center().children(buttons)).into_any_element()
}

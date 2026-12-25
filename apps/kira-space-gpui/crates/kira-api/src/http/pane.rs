//! The request view's frame: head, toolbars, request pane and the splitter above the response.

use kira_core::view::method::method_badge;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::data_of;
use kira_ui::controls::tool_button;
use kira_ui::panel::toolbar;
use kira_ui::{ScrollThumbs as _, ThumbsOf as _};

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kira_core::dialogs::context_menu::MenuItem;
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::t;
use kira_core::view::run_state::run_state;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::HTTP_METHODS;
use kira_studio::api::request::{BodyMode, RequestPane};
use kira_studio::api::url;
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::forms::{ToggleGroup, ToggleItem, ToggleSize, ToggleVariant, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;

use super::view::HttpView;
use crate::request::{
    FindHost as _, Frame, Head, RequestChrome as _, RequestView as _, Side, picker_trigger, pressed,
};

impl HttpView {
    /// The chords of the focused view.
    fn register(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.register_keys(
            &[
                (ShortcutId::ViewRun, |view, _, cx| view.send(cx)),
                (ShortcutId::ViewRefresh, |view, _, cx| view.send(cx)),
                (ShortcutId::FormSave, Self::save),
                (ShortcutId::ApiCopyAsCurl, Self::copy_as_curl),
                (ShortcutId::ApiEditRaw, Self::edit_raw),
                (ShortcutId::ViewFind, Self::toggle_response_find),
            ],
            window,
            cx,
        );
    }

    fn head(&self, cx: &mut Context<Self>) -> AnyElement {
        let chip = method_badge("http-method-chip", self.core.state.method.clone());
        let unresolved = self.unresolved_names();
        let unresolved =
            (!unresolved.is_empty()).then(|| (unresolved.len(), self.unresolved_hint(cx)));
        let parts = Head {
            prefix: "http",
            glyph: "globe",
            chip: Some(chip.into_any_element()),
            unresolved,
            save: Self::save,
        };
        self.head_row(parts, cx)
    }

    fn send_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.run.running;
        let [refresh, stop] = Self::run_buttons(
            ("http-request-refresh", "http-request-stop"),
            running,
            |view, _, cx| view.send(cx),
            |view, _, cx| view.stop(cx),
            cx,
        );
        let view = cx.weak_entity();
        let press = |run| pressed(view.clone(), run);
        let mut bar = toolbar()
            .child(refresh)
            .child(stop)
            .child(self.method_picker(cx))
            .child(mark(
                "url-field",
                div()
                    .flex_1()
                    .min_w_0()
                    .child(mark("field-box", data_of(self.url_field.clone()).w_full())),
            ));
        let settings = kira_core::settings::SettingsStore::get(cx).api;
        if !self
            .core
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
                .label(send.clone())
                .tooltip(tooltip_card(send).shortcut(chord(ShortcutId::ViewRun, cx)))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::Kira)
                .pending(running)
                .on_press(press(|view, _, cx| view.send(cx))),
        );
        let curl = t(cx, studio::API_COPY_AS_CURL_TITLE, &[]);
        let core = &mut self.core;
        let state = run_state(&core.tab_id, &core.tr, &mut core.tick, cx);
        // The web's `ml-auto` spacer: it takes a gap of its own.
        bar.child(div())
            .child(state)
            .child(
                tool_button("http-copy-as-curl", "terminal", curl.clone())
                    .tooltip(tooltip_card(curl).shortcut(chord(ShortcutId::ApiCopyAsCurl, cx)))
                    .on_press(press(Self::copy_as_curl)),
            )
            .child(self.edit_raw_button(press(Self::edit_raw), cx))
            .child(self.incognito_button("http-incognito-toggle", cx))
            .into_any_element()
    }

    fn edit_raw_button(
        &self,
        press: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> impl gpui::IntoElement {
        let editable = crate::raw_text::editable(self.core.state.body_mode);
        let title = t(cx, studio::API_EDIT_RAW_TITLE, &[]);
        let tip = if editable {
            title.clone()
        } else {
            t(cx, studio::HTTP_EDIT_RAW_UNAVAILABLE_TOOLTIP, &[])
        };
        tool_button("http-edit-raw", "code", title)
            .disabled(!editable)
            .tooltip(tooltip_card(tip).shortcut(chord(ShortcutId::ApiEditRaw, cx)))
            .on_press(press)
    }

    fn pane_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.core.state;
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
        let body_label = t(cx, common::BODY_LABEL, &[]);
        // A form body shows how many fields it sends; the other modes name themselves.
        let (body_label, body_count) = match state.body_mode {
            BodyMode::Urlencoded | BodyMode::Formdata => (body_label, body),
            _ if body.is_empty() => (body_label, body),
            _ => (format!("{body_label} {body}"), String::new()),
        };
        let items = vec![
            ("params", t(cx, studio::HTTP_PANE_PARAMS_LABEL, &[])),
            ("headers", t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[])),
            ("body", body_label),
            ("settings", t(cx, common::MODULE_SETTINGS_LABEL, &[])),
        ];
        let settings_count = match overrides {
            0 => String::new(),
            n => n.to_string(),
        };
        let counts = [
            named(&mut params.iter().map(|p| !p.name.is_empty())),
            named(
                &mut state
                    .headers
                    .iter()
                    .map(|r| r.enabled && !r.name.trim().is_empty()),
            ),
            body_count,
            settings_count,
        ]
        .map(|n| (!n.is_empty()).then(|| n.into()));
        let shown = pane_value(state.request_pane);
        let view = cx.weak_entity();
        let toggle = counted_segmented(
            "http-request-pane-toggle",
            "http-request-pane",
            items,
            counts.to_vec(),
            shown,
            ToggleVariant::Default,
            move |value, window, cx| {
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.request_pane = pane_of(value));
                })
                .ok();
            },
        );
        let mut bar = toolbar().child(toggle);
        if self.filterable() {
            let ids = ("http-field-filter-toggle", "http-field-descriptions-toggle");
            bar = bar.children(self.field_buttons(ids, cx));
        }
        bar = bar.children(self.find_toggle(Side::Request, "http-request-find-toggle", cx));
        self.end_pane_bar(bar, "http-variables-overview-toggle", cx)
    }

    fn filterable(&self) -> bool {
        match self.core.state.request_pane {
            RequestPane::Params | RequestPane::Headers => true,
            RequestPane::Body => matches!(
                self.core.state.body_mode,
                BodyMode::Urlencoded | BodyMode::Formdata
            ),
            RequestPane::Settings => false,
        }
    }

    fn method_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let method = self.core.state.method.clone();
        let colour = crate::row::method_colour(&method).hsla();
        let value = div()
            .font_data()
            .medium()
            .text_color(colour)
            .child(text(method.clone()));
        picker_trigger("http-method-select", value)
            .data("value", method)
            .data("class", "font-data")
            .on_press(Self::opens_menu(
                cx.weak_entity(),
                Self::method_menu,
                Some("method-menu"),
            ))
            .into_any_element()
    }

    fn method_menu(&self, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let rows = HTTP_METHODS
            .iter()
            .map(|method| {
                let testid = format!("method-menu-item-{method}");
                let run = move |view: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    view.change(window, cx, |state| (*method).clone_into(&mut state.method));
                };
                self.choice((*method).to_owned(), testid, (*method).to_owned(), run, cx)
            })
            .collect();
        vec![MenuItem::Radio {
            id: "method".into(),
            value: Some(self.core.state.method.clone().into()),
            items: rows,
        }]
    }

    fn request_pane(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let content = match self.core.state.request_pane {
            RequestPane::Params => self.scrolled("http-params-scroll", &self.tables.params),
            RequestPane::Headers => self.scrolled("http-headers-scroll", &self.tables.headers),
            RequestPane::Body => self.body_pane(cx),
            RequestPane::Settings => {
                let scroller = div()
                    .id("http-settings-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .child(self.settings_pane(window, cx))
                    .thumbs_of(&self.settings_scroll);
                mark("http-settings-scroll", scroller)
                    .scroll(&self.settings_scroll)
                    .into_any_element()
            }
        };
        let mut pane = column(Space::S0).size_full().min_h_0();
        if self.core.filter_open && self.filterable() {
            pane = pane.child(self.filter_box("http-field-filter", cx));
        }
        mark("http-request-pane", pane.child(content)).into_any_element()
    }

    pub(super) fn scrolled<V: Render>(
        &self,
        id: &'static str,
        content: &gpui::Entity<V>,
    ) -> AnyElement {
        column(Space::S0)
            .id(id)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(content.clone())
            .thumbs()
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
        let find = self.find_bar(Side::Request, cx);
        let parts = Frame {
            find,
            testid: "http-request-view",
            response_slot: "http-response-pane-slot",
            error: "http-request-error",
            request: self.request_pane(window, cx),
            response: self.response_pane(window, cx).into_any_element(),
            head: self.head(cx),
            toolbar: self.send_bar(cx),
            pane_bar: self.pane_bar(cx),
        };
        self.request_frame(parts, window, cx)
    }
}

/// A switch whose items are `<prefix>-<value>`, under the group mark `group`: tabs, or the web's
/// bordered group with `ToggleVariant::Outline`.
pub(crate) fn segmented(
    group: &'static str,
    prefix: &'static str,
    items: Vec<(&'static str, String)>,
    selected: &'static str,
    variant: ToggleVariant,
    pick: impl Fn(&'static str, &mut Window, &mut App) + 'static,
) -> AnyElement {
    tipped_segmented(group, prefix, items, Vec::new(), selected, variant, pick)
}

/// `segmented` with a hover line per item, in item order.
pub(crate) fn tipped_segmented(
    group: &'static str,
    prefix: &'static str,
    items: Vec<(&'static str, String)>,
    tips: Vec<SharedString>,
    selected: &'static str,
    variant: ToggleVariant,
    pick: impl Fn(&'static str, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let toggle = toggles(group, prefix, items, selected, variant, pick);
    toggle.tooltips(tips).into_any_element()
}

/// `segmented` with a count chip per item, in item order.
fn counted_segmented(
    group: &'static str,
    prefix: &'static str,
    items: Vec<(&'static str, String)>,
    counts: Vec<Option<SharedString>>,
    selected: &'static str,
    variant: ToggleVariant,
    pick: impl Fn(&'static str, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let toggle = toggles(group, prefix, items, selected, variant, pick);
    toggle
        .counts("http-request-pane-count", counts)
        .into_any_element()
}

fn toggles(
    group: &'static str,
    prefix: &'static str,
    items: Vec<(&'static str, String)>,
    selected: &'static str,
    variant: ToggleVariant,
    pick: impl Fn(&'static str, &mut Window, &mut App) + 'static,
) -> ToggleGroup {
    let values: Vec<&'static str> = items.iter().map(|(value, _)| *value).collect();
    let items = items
        .into_iter()
        .map(|(value, label)| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        })
        .collect();
    toggle_group(group, items, vec![selected.into()])
        .item_prefix(prefix)
        .variant(variant)
        .size(ToggleSize::Kira)
        .on_change(move |next, window, cx| {
            // A press on the selected item empties the selection, and still picks it.
            let value = next
                .first()
                .and_then(|next| values.iter().find(|v| **v == next.as_ref()))
                .copied()
                .unwrap_or(selected);
            pick(value, window, cx);
        })
}

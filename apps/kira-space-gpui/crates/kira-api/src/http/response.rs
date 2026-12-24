//! The response area: status line, body and headers of the last send.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::behaviour::query::matches_query;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator, format};
use kira_studio::api::request::{ResponsePane, ResponseView};
use kira_studio::beautify::{self, Mode};
use kira_studio::environments::matrix::history_at;
use kira_ui::controls::{AlertVariant, ButtonVariant, action_button, alert, empty_state};
use kira_ui::forms::{ToggleItem, search_field, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::httpclient::Response;

use super::history::History;
use super::pane::segmented;
use super::raw::Raw;
use super::status::status_chip;
use super::view::HttpView;
use crate::request::{Find, FindHost};

pub(super) struct ResponseArea {
    body: Entity<Editor>,
    filter: Entity<InputState>,
    pub(super) history: History,
    pub(super) raw: Raw,
    pub(super) find: Find,
    /// What the body editor last took: send number, view and viewed entry.
    shown: Option<(u64, ResponseView, Option<String>)>,
    sends: u64,
    _subscription: Subscription,
}

impl ResponseArea {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HttpView>) -> Self {
        let options = EditorOptions {
            label: t(cx, common::BODY_LABEL, &[]).into(),
            readonly: true,
            flush: true,
            soft_wrap: true,
            ..EditorOptions::default()
        };
        let body = Editor::new(options, "", window, cx);
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(
                cx,
                studio::HTTP_RESPONSE_HEADERS_FILTER_PLACEHOLDER,
                &[],
            ))
        });
        let subscription = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            history: History::new(window, cx),
            raw: Raw::new(window, cx),
            find: Find::new(window, cx),
            body,
            filter,
            shown: None,
            sends: 0,
            _subscription: subscription,
        }
    }
}

impl FindHost for HttpView {
    fn find_state(&self) -> &Find {
        &self.response.find
    }

    fn find_state_mut(&mut self) -> &mut Find {
        &mut self.response.find
    }

    fn findable(&self) -> bool {
        matches!(
            self.state.response_pane,
            ResponsePane::Body | ResponsePane::Raw
        )
    }

    fn find_targets(&self) -> Vec<Entity<Editor>> {
        match self.state.response_pane {
            ResponsePane::Body => vec![self.response.body_editor()],
            ResponsePane::Raw => self.response.raw.editors(),
            _ => Vec::new(),
        }
    }

    fn find_editors(&self) -> Vec<Entity<Editor>> {
        let mut editors = self.response.raw.editors();
        editors.push(self.response.body_editor());
        editors
    }
}

impl ResponseArea {
    pub(super) fn body_editor(&self) -> Entity<Editor> {
        self.body.clone()
    }
}

/// JSON, else XML when it is bracketed: tagless text parses as XML too.
pub(super) fn pretty(body: &str) -> Option<(EditorLanguage, String)> {
    if let Ok(text) = beautify::json(body, Mode::Indented) {
        return Some((EditorLanguage::Json, text));
    }
    let trimmed = body.trim();
    if !(trimmed.starts_with('<') && trimmed.ends_with('>')) {
        return None;
    }
    beautify::xml(body, Mode::Indented)
        .ok()
        .map(|text| (EditorLanguage::Xml, text))
}

impl HttpView {
    pub(super) fn show_response(&mut self, cx: &mut Context<Self>) {
        self.response.sends += 1;
        self.response.history.viewing = None;
        cx.notify();
    }

    fn sync_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = (
            self.response.sends,
            self.state.response_view,
            self.response.history.viewing_id().map(str::to_owned),
        );
        if self.response.shown.as_ref() == Some(&want) {
            return;
        }
        let Some(response) = self.shown_response() else {
            return;
        };
        let view = want.1;
        self.response.shown = Some(want);
        let formatted = pretty(&response.body);
        let language = formatted
            .as_ref()
            .map_or(EditorLanguage::Text, |(language, _)| *language);
        let text = match formatted {
            Some((_, text)) if view == ResponseView::Pretty => text,
            _ => response.body.clone(),
        };
        self.response.body.update(cx, |editor, cx| {
            editor.set_language(language, cx);
            editor.set_text(text, window, cx);
        });
    }

    fn status_row(&self, response: &Response, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let translator = Translator::new(Clock::locale(cx).clone());
        let elapsed = format::duration(&translator, response.elapsed_ms as f64);
        let status = format!("{} {}", response.status, response.status_text);
        let item = |value: &'static str, label: String| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        };
        let shown = match self.state.response_view {
            ResponseView::Pretty => "pretty",
            ResponseView::Raw => "raw",
        };
        let view = cx.weak_entity();
        let views = toggle_group(
            "http-response-view",
            vec![
                item("pretty", t(cx, studio::HTTP_VIEW_PRETTY_LABEL, &[])),
                item("raw", t(cx, common::RAW_LABEL, &[])),
            ],
            vec![shown.into()],
        )
        .on_change(move |values, window, cx| {
            let Some(picked) = values.iter().find(|v| v.as_ref() != shown) else {
                return;
            };
            let next = if picked.as_ref() == "raw" {
                ResponseView::Raw
            } else {
                ResponseView::Pretty
            };
            view.update(cx, |view, cx| {
                view.change(window, cx, |state| state.response_view = next);
            })
            .ok();
        });
        vec![
            status_chip("http-status", response.status, status, cx),
            div().flex_1().into_any_element(),
            mark(
                "http-elapsed",
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(elapsed)),
            )
            .into_any_element(),
            mark(
                "http-body-bytes",
                div()
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(format::bytes(response.body_bytes as f64))),
            )
            .into_any_element(),
            views.into_any_element(),
        ]
    }

    pub(super) fn response_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_body(window, cx);
        self.sync_history(self.response.sends, cx);
        let response = self.shown_response();
        let pane = match self.state.response_pane {
            ResponsePane::Body => "body",
            ResponsePane::Headers => "headers",
            ResponsePane::History => "history",
            ResponsePane::Raw => "raw",
        };
        let view = cx.weak_entity();
        let panes = segmented(
            "http-response-pane-toggle",
            "http-response-pane",
            vec![
                ("body", t(cx, common::BODY_LABEL, &[])),
                ("headers", t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[])),
                ("history", t(cx, common::MODULE_HISTORY_LABEL, &[])),
                ("raw", t(cx, common::RAW_LABEL, &[])),
            ],
            pane,
            move |value, window, cx| {
                let next = match value {
                    "headers" => ResponsePane::Headers,
                    "history" => ResponsePane::History,
                    "raw" => ResponsePane::Raw,
                    _ => ResponsePane::Body,
                };
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.response_pane = next);
                })
                .ok();
            },
            window,
            cx,
        );
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_3))
            .px(px(lengths::S_3))
            .h(px(lengths::BAR_H));
        match &response {
            Some(response) => bar = bar.children(self.status_row(response, cx)),
            None => bar = bar.child(div().flex_1()),
        }
        bar = bar
            .children(self.find_toggle("http-find-toggle", cx))
            .child(panes);
        let bar = mark("response-status-row", bar);
        let empty = || {
            empty_state(t(cx, studio::COMMON_RESPONSE_EMPTY_EMPTY, &[]))
                .icon("arrow-right")
                .into_any_element()
        };
        let content = match (&response, pane) {
            (_, "history") => self.history_pane(cx),
            (_, "raw") => self.raw_pane(window, cx),
            (None, "headers") => {
                mark("http-response-headers", div().child(empty())).into_any_element()
            }
            (None, _) => self.empty_body(cx),
            (Some(response), "headers") => self.response_headers(response, cx),
            (Some(response), _) if response.body_encoding == "base64" => {
                let size = format::bytes(response.body_bytes as f64);
                let note = t(
                    cx,
                    studio::HTTP_RESPONSE_BINARY_STATUS,
                    &[("size", size.into())],
                );
                mark(
                    "http-response-binary",
                    div()
                        .p(px(lengths::S_3))
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(note)),
                )
                .into_any_element()
            }
            (Some(_), _) => mark(
                "response-body",
                div().size_full().child(self.response.body.clone()),
            )
            .into_any_element(),
        };
        let mut column = div().flex().flex_col().size_full().min_h_0();
        if let Some(error) = self.run.error.clone() {
            column = column.child(mark(
                "http-send-error",
                div().child(alert(AlertVariant::Error).child(text(error))),
            ));
        }
        column = column.child(bar);
        column = column.children(self.find_bar(cx));
        column = column.children(self.history_notes(cx));
        if let Some(response) = &response {
            if response.body_truncated {
                let size = format::bytes(response.body_bytes as f64);
                let note = t(
                    cx,
                    studio::HTTP_RESPONSE_TRUNCATED_DESCRIPTION,
                    &[("size", size.into())],
                );
                column = column.child(mark(
                    "http-body-truncated",
                    div().child(alert(AlertVariant::Warn).child(text(note))),
                ));
            }
            if !response.redirects.is_empty() {
                let args = [
                    ("count", Arg::from(response.redirects.len() as i64)),
                    ("url", Arg::from(response.final_url.as_str())),
                ];
                let caption = t(cx, studio::HTTP_RESPONSE_REDIRECTS_STATUS, &args);
                column = column.child(mark(
                    "http-redirects",
                    div()
                        .px(px(lengths::S_3))
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(caption)),
                ));
            }
        }
        column = column.child(div().flex_1().min_h_0().child(content));
        mark("http-response-pane", column).into_any_element()
    }

    /// The viewed history entry's response, else the live one.
    fn shown_response(&self) -> Option<Response> {
        match &self.response.history.viewing {
            Some(snapshot) => Some(snapshot.response.clone()),
            None => self.run.response.clone(),
        }
    }

    fn empty_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut empty =
            empty_state(t(cx, studio::COMMON_RESPONSE_EMPTY_EMPTY, &[])).icon("arrow-right");
        let count = self.response.history.entries.len();
        if count > 0 {
            let args = [("count", Arg::from(count as i64))];
            let view = cx.weak_entity();
            empty = empty.child(
                action_button("http-history-hint")
                    .label(t(cx, studio::HTTP_RESPONSE_VIEW_HISTORY_LABEL, &args))
                    .variant(ButtonVariant::Link)
                    .on_press(move |window, cx| {
                        view.update(cx, |view, cx| {
                            view.change(window, cx, |state| {
                                state.response_pane = ResponsePane::History;
                            });
                        })
                        .ok();
                    }),
            );
        }
        empty.into_any_element()
    }

    /// What a viewed history entry says about itself.
    fn history_notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(snapshot) = &self.response.history.viewing else {
            return Vec::new();
        };
        let note = |testid: &'static str, variant: AlertVariant, message: String| {
            mark(testid, div().child(alert(variant).child(text(message)))).into_any_element()
        };
        let time = format::clock_time(history_at(&snapshot.entry.sent_at), &Clock::zone(cx))
            .unwrap_or_default();
        let args = [
            ("time", Arg::from(time)),
            ("method", Arg::from(snapshot.entry.method.as_str())),
            ("url", Arg::from(snapshot.entry.url.as_str())),
        ];
        let viewing = t(cx, studio::HTTP_RESPONSE_VIEWING_STATUS, &args);
        let back = if self.run.response.is_some() {
            t(cx, studio::GRPC_RESPONSE_BACK_TO_LATEST_LABEL, &[])
        } else {
            t(cx, common::ACTION_CLOSE_LABEL, &[])
        };
        let view = cx.weak_entity();
        let button = action_button("http-history-back")
            .label(back)
            .variant(ButtonVariant::Link)
            .on_press(move |_, cx| {
                view.update(cx, |view, cx| view.back_to_latest(cx)).ok();
            });
        let mut notes = vec![
            div()
                .flex()
                .items_center()
                .child(div().flex_1().min_w_0().child(note(
                    "http-history-band",
                    AlertVariant::Info,
                    viewing,
                )))
                .child(button)
                .into_any_element(),
        ];
        let size = format::bytes(snapshot.response.body_bytes as f64);
        if snapshot.body_storage_truncated {
            let args = [("size", Arg::from(format::bytes(256.0 * 1024.0)))];
            let message = t(cx, studio::HTTP_RESPONSE_BODY_KEPT_DESCRIPTION, &args);
            notes.push(note("http-history-truncated", AlertVariant::Info, message));
        }
        if snapshot.request_fields_elided {
            let message = t(cx, studio::HTTP_HISTORY_FIELDS_ELIDED_DESCRIPTION, &[]);
            notes.push(note(
                "http-history-fields-elided",
                AlertVariant::Info,
                message,
            ));
        }
        if !snapshot.body_stored {
            let args = [("size", Arg::from(size))];
            let message = t(cx, studio::HTTP_RESPONSE_BINARY_NOT_KEPT_DESCRIPTION, &args);
            notes.push(note(
                "http-history-binary-note",
                AlertVariant::Info,
                message,
            ));
        }
        notes
    }

    fn response_headers(&self, response: &Response, cx: &mut Context<Self>) -> AnyElement {
        let query = self.response.filter.read(cx).value().trim().to_owned();
        let shown: Vec<_> = response
            .headers
            .iter()
            .filter(|h| matches_query(&h.name, &query) || matches_query(&h.value, &query))
            .collect();
        let mut column = div().flex().flex_col().size_full().min_h_0().child(
            div().flex_none().p(px(lengths::S_2)).child(search_field(
                "http-response-headers-filter",
                &self.response.filter,
                t(cx, studio::HTTP_RESPONSE_HEADERS_FILTER_PLACEHOLDER, &[]),
                t(cx, common::ACTION_CLEAR_LABEL, &[]),
            )),
        );
        if !query.is_empty() {
            let args = [
                ("shown", Arg::from(shown.len() as i64)),
                ("count", Arg::from(response.headers.len() as i64)),
            ];
            let count = t(cx, studio::HTTP_RESPONSE_HEADERS_COUNT_STATUS, &args);
            column = column.child(mark(
                "http-response-headers-count",
                div()
                    .px(px(lengths::S_3))
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(count)),
            ));
        }
        let rows = shown.into_iter().map(|h| {
            mark(
                "response-header-row",
                div()
                    .flex()
                    .gap(px(lengths::S_3))
                    .child(
                        div()
                            .flex_none()
                            .w(px(160.0))
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(h.name.clone())),
                    )
                    .child(div().flex_1().min_w_0().child(text(h.value.clone()))),
            )
        });
        column = column.child(
            div()
                .id("http-response-headers-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(lengths::S_3))
                .children(rows),
        );
        mark("http-response-headers", column).into_any_element()
    }
}

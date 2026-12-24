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
use kira_ui::controls::{AlertVariant, alert, empty_state};
use kira_ui::forms::{ToggleItem, search_field, toggle_group};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::httpclient::Response;

use super::view::HttpView;

pub(super) struct ResponseArea {
    body: Entity<Editor>,
    filter: Entity<InputState>,
    /// The response and view the editor last took, by send number.
    shown: Option<(u64, ResponseView)>,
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
            body,
            filter,
            shown: None,
            sends: 0,
            _subscription: subscription,
        }
    }
}

/// JSON, else XML when it is bracketed: tagless text parses as XML too.
fn pretty(body: &str) -> Option<(EditorLanguage, String)> {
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
        cx.notify();
    }

    fn sync_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = (self.response.sends, self.state.response_view);
        if self.response.shown == Some(want) {
            return;
        }
        let Some(response) = &self.run.response else {
            return;
        };
        self.response.shown = Some(want);
        let formatted = pretty(&response.body);
        let language = formatted
            .as_ref()
            .map_or(EditorLanguage::Text, |(language, _)| *language);
        let text = match formatted {
            Some((_, text)) if want.1 == ResponseView::Pretty => text,
            _ => response.body.clone(),
        };
        self.response.body.update(cx, |editor, cx| {
            editor.set_language(language, cx);
            editor.set_text(text, window, cx);
        });
    }

    fn status_row(&self, response: &Response, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tone = if response.status < 400 { "ok" } else { "err" };
        let colour = if response.status < 400 {
            colours::OK
        } else {
            colours::ERROR
        };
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
            mark(
                "http-status",
                div().text_color(colour.hsla()).child(text(status)),
            )
            .data("tone", tone)
            .into_any_element(),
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
        let response = self.run.response.clone();
        let pane = match self.state.response_pane {
            ResponsePane::Headers => "headers",
            _ => "body",
        };
        let item = |value: &'static str, label: String| ToggleItem {
            value: value.into(),
            label: label.into(),
            icon: None,
        };
        let view = cx.weak_entity();
        let panes = toggle_group(
            "http-response-pane",
            vec![
                item("body", t(cx, common::BODY_LABEL, &[])),
                item("headers", t(cx, studio::HTTP_PANE_HEADERS_LABEL, &[])),
            ],
            vec![pane.into()],
        )
        .on_change(move |values, window, cx| {
            let Some(picked) = values.iter().find(|v| v.as_ref() != pane) else {
                return;
            };
            let next = if picked.as_ref() == "headers" {
                ResponsePane::Headers
            } else {
                ResponsePane::Body
            };
            view.update(cx, |view, cx| {
                view.change(window, cx, |state| state.response_pane = next);
            })
            .ok();
        });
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
        bar = bar.child(panes);
        let mut column = div().flex().flex_col().size_full().min_h_0();
        if let Some(error) = self.run.error.clone() {
            column = column.child(mark(
                "http-send-error",
                div().child(alert(AlertVariant::Error).child(text(error))),
            ));
        }
        column = column.child(bar);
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
        let empty = || {
            empty_state(t(cx, studio::COMMON_RESPONSE_EMPTY_EMPTY, &[]))
                .icon("arrow-right")
                .into_any_element()
        };
        let content = match (&response, pane) {
            (None, "headers") => {
                mark("http-response-headers", div().child(empty())).into_any_element()
            }
            (None, _) => empty(),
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
        column = column.child(div().flex_1().min_h_0().child(content));
        mark("http-response-pane", column).into_any_element()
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

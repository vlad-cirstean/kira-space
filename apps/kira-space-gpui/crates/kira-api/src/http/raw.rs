//! The Raw pane: the bytes sent and received, or what a stored entry lets us rebuild.

use gpui::{
    AnyElement, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use kira_core::text::t;
use kira_editor::{Editor, EditorOptions};
use kira_i18n::messages::catalog::studio;
use kira_i18n::{Arg, format};
use kira_studio::api::request::{BodyMode, default_content_type};
use kira_studio::api::template::query_escape;
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, action_button, alert, empty_state,
};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::httpclient::Response;
use kira_wire::model::{ResponseHistoryRequest, ResponseHistorySnapshot};

use super::view::HttpView;

/// The stored body cap the backend applies.
const STORED_CAP: f64 = 256.0 * 1024.0;

pub(super) struct Raw {
    request: Entity<Editor>,
    response: Entity<Editor>,
}

impl Raw {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HttpView>) -> Self {
        let request = t(cx, studio::HTTP_RAW_COPY_REQUEST_LABEL, &[]);
        let response = t(cx, studio::HTTP_RAW_COPY_RESPONSE_LABEL, &[]);
        let mut editor = |label: String| {
            let options = EditorOptions {
                label: label.into(),
                readonly: true,
                soft_wrap: true,
                ..EditorOptions::default()
            };
            Editor::new(options, "", window, cx)
        };
        Self {
            request: editor(request),
            response: editor(response),
        }
    }
}

/// A stored entry's request as HTTP/1.1 text; `formdata` and `file` are never stored.
fn stored_request(request: &ResponseHistoryRequest) -> String {
    let mut lines = vec![format!("{} {} HTTP/1.1", request.method, request.url)];
    lines.extend(
        request
            .headers
            .iter()
            .map(|h| format!("{}: {}", h.name, h.value)),
    );
    let body = &request.body;
    let mode: BodyMode = serde_json::from_value(body.mode.clone().into()).unwrap_or(BodyMode::None);
    let content_type = default_content_type(mode, &body.code_language);
    let typed = request
        .headers
        .iter()
        .any(|h| h.name.trim().eq_ignore_ascii_case("content-type"));
    if mode != BodyMode::None && !content_type.is_empty() && !typed {
        lines.push(format!("Content-Type: {content_type}"));
    }
    let text = match mode {
        BodyMode::Raw => body.raw.clone(),
        BodyMode::Code => body.code.clone(),
        BodyMode::Urlencoded => body
            .url_encoded
            .iter()
            .map(|f| format!("{}={}", query_escape(&f.name), query_escape(&f.value)))
            .collect::<Vec<_>>()
            .join("&"),
        _ => String::new(),
    };
    format!("{}\n\n{text}", lines.join("\n"))
}

fn stored_response(response: &Response) -> String {
    let mut lines = vec![format!(
        "{} {} {}",
        response.proto, response.status, response.status_text
    )];
    lines.extend(
        response
            .headers
            .iter()
            .map(|h| format!("{}: {}", h.name, h.value)),
    );
    format!("{}\n\n{}", lines.join("\n"), response.body)
}

fn note(testid: &'static str, variant: AlertVariant, message: String) -> AnyElement {
    mark(testid, div().child(alert(variant).child(text(message))))
        .data("tone", variant.name())
        .into_any_element()
}

fn copy(testid: &'static str, label: String, value: String) -> AnyElement {
    action_button(testid)
        .icon("copy")
        .variant(ButtonVariant::Toolbar)
        .size(ButtonSize::KiraIcon)
        .tooltip(kira_ui::overlay::tooltip_card(label))
        .on_press(move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(value.clone())))
        .into_any_element()
}

impl HttpView {
    pub(super) fn raw_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let viewed: Option<ResponseHistorySnapshot> = self.response.history.viewing.clone();
        let live = self.run.response.clone();
        let response = viewed.as_ref().map(|s| &s.response).or(live.as_ref());
        let wire = response.and_then(|r| r.wire.as_ref());
        let empty = |message: String, icon: &'static str| {
            let state = empty_state(message).icon(icon);
            mark("http-raw-pane", div().size_full().child(state)).into_any_element()
        };
        let Some(response) = response else {
            return empty(
                t(cx, studio::COMMON_RESPONSE_EMPTY_EMPTY, &[]),
                "arrow-right",
            );
        };
        if wire.is_none() && viewed.is_none() {
            return empty(
                t(cx, studio::HTTP_RAW_UNAVAILABLE_EMPTY, &[]),
                "file-binary",
            );
        }
        let mut notes = Vec::new();
        let (request_text, response_text, caption) = match (wire, &viewed) {
            (Some(wire), _) => {
                let (fidelity, tone) = match wire.fidelity.as_str() {
                    "exact" => (studio::HTTP_RAW_EXACT_DESCRIPTION, AlertVariant::Info),
                    "http2" => (studio::HTTP_RAW_HTTP2_DESCRIPTION, AlertVariant::Warn),
                    _ => (studio::HTTP_RAW_PROXIED_DESCRIPTION, AlertVariant::Warn),
                };
                notes.push(note("http-wire-fidelity", tone, t(cx, fidelity, &[])));
                if wire.masked_secrets > 0 {
                    let args = [
                        ("count", Arg::from(wire.masked_secrets)),
                        ("placeholder", Arg::from("{{name}}")),
                        (
                            "copyAsCurl",
                            Arg::from(t(cx, studio::API_COPY_AS_CURL_TITLE, &[])),
                        ),
                    ];
                    let message = t(cx, studio::HTTP_RAW_MASKED_DESCRIPTION, &args);
                    notes.push(note("http-wire-masking-note", AlertVariant::Info, message));
                }
                if wire.request_body_elided {
                    let message = t(cx, studio::HTTP_RAW_ELIDED_DESCRIPTION, &[]);
                    notes.push(note("http-wire-elision-note", AlertVariant::Info, message));
                }
                let caption = match &viewed {
                    Some(s) => caption_of(&s.entry.method, &s.entry.url, cx),
                    None => t(cx, studio::HTTP_RAW_REQUEST_PENDING_LABEL, &[]),
                };
                let received = format!("{}\n{}", wire.response_head, response.body);
                (wire.request.clone(), received, caption)
            }
            (None, Some(s)) => {
                let message = t(cx, studio::HTTP_RAW_RECONSTRUCTED_DESCRIPTION, &[]);
                notes.push(note("http-raw-reconstructed", AlertVariant::Info, message));
                if s.request_body_storage_truncated {
                    let size = format::bytes(STORED_CAP);
                    let args = [("size", Arg::from(size))];
                    let message = t(cx, studio::HTTP_RAW_BODY_KEPT_DESCRIPTION, &args);
                    notes.push(note(
                        "http-history-request-truncated",
                        AlertVariant::Info,
                        message,
                    ));
                }
                if s.request_fields_elided {
                    let message = t(cx, studio::HTTP_HISTORY_FIELDS_ELIDED_DESCRIPTION, &[]);
                    notes.push(note(
                        "http-history-request-fields-elided",
                        AlertVariant::Info,
                        message,
                    ));
                }
                (
                    stored_request(&s.request),
                    stored_response(response),
                    caption_of(&s.entry.method, &s.entry.url, cx),
                )
            }
            (None, None) => unreachable!("returned above"),
        };
        let order = wire.is_some();
        for (editor, value) in [
            (&self.response.raw.request, &request_text),
            (&self.response.raw.response, &response_text),
        ] {
            if editor.read(cx).text(cx) != value.as_str() {
                let value = value.clone();
                editor.update(cx, |editor, cx| editor.set_text(value, window, cx));
            }
        }
        let section = |testid: &'static str,
                       caption: AnyElement,
                       button: AnyElement,
                       editor: &Entity<Editor>| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .h(px(240.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(div().flex_1().min_w_0().child(caption))
                        .child(button),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(mark(testid, div().size_full().child(editor.clone()))),
                )
        };
        let request_copy = copy(
            "http-wire-request-copy",
            t(cx, studio::HTTP_RAW_COPY_REQUEST_LABEL, &[]),
            request_text,
        );
        let response_copy = copy(
            "http-wire-response-copy",
            t(cx, studio::HTTP_RAW_COPY_RESPONSE_LABEL, &[]),
            response_text,
        );
        let caption = mark(
            "http-wire-request-caption",
            div()
                .truncate()
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(caption)),
        )
        .into_any_element();
        let mut column = div()
            .id("http-raw-scroll")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(lengths::S_2))
            .p(px(lengths::S_3))
            .children(notes)
            .child(section(
                "http-wire-request-editor",
                caption,
                request_copy,
                &self.response.raw.request,
            ))
            .child(section(
                "http-wire-response-editor",
                div().child(text("←")).into_any_element(),
                response_copy,
                &self.response.raw.response,
            ));
        if order {
            let message = t(cx, studio::HTTP_RAW_HEADER_ORDER_DESCRIPTION, &[]);
            column = column.child(note("http-wire-order-note", AlertVariant::Info, message));
        }
        mark("http-raw-pane", column).into_any_element()
    }
}

fn caption_of(method: &str, url: &str, cx: &gpui::App) -> String {
    let args = [("method", Arg::from(method)), ("url", Arg::from(url))];
    t(cx, studio::HTTP_RAW_REQUEST_CAPTION_LABEL, &args)
}

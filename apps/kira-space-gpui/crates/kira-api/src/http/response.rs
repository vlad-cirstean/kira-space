//! The response area: status line, body and headers of the last send.

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
};
use gpui_component::input::InputState;
use kira_core::behaviour::query::matches_query;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, Translator, format};
use kira_studio::api::request::{BodyMode, RequestPane, ResponsePane, ResponseView};
use kira_studio::beautify::{self, Mode};
use kira_studio::environments::matrix::history_at;
use kira_ui::ScrollThumbs as _;
use kira_ui::Space;
use kira_ui::Width;
use kira_ui::controls::{
    AlertVariant, ButtonVariant, InlineKind, action_button, alert, empty_state, inline_state,
};
use kira_ui::forms::{ToggleVariant, search_field};
use kira_ui::mark::{mark, text};
use kira_ui::panel::toolbar;
use kira_ui::spacer;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_wire::httpclient::Response;
use kira_wire::model::ResponseHistorySnapshot;
use std::ops::Deref;
use std::rc::Rc;

use super::history::History;
use super::pane::segmented;
use super::raw::Raw;
use super::status::status_chip;
use super::view::HttpView;
use crate::request::{Find, FindHost, HistoryHost as _, RequestView as _, Side, filter_input};

/// Bodies up to this are formatted in place, as the web's `INLINE_CHARS`.
const INLINE_BYTES: usize = 64 * 1024;

pub(super) struct ResponseArea {
    body: Entity<Editor>,
    filter: Entity<InputState>,
    pub(super) history: History,
    pub(super) raw: Raw,
    pub(super) find: Find,
    /// What the body editor last took: send number, view and viewed entry.
    shown: Option<(u64, ResponseView, Option<String>)>,
    /// The format pass of a large body, off the UI thread; replacing it cancels the old one.
    formatting: Option<Task<()>>,
    sends: u64,
    /// The history entries ticked for a compare, at most two.
    pub(super) ticked: Vec<String>,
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
        let (filter, subscription) =
            filter_input(studio::HTTP_RESPONSE_HEADERS_FILTER_PLACEHOLDER, window, cx);
        Self {
            history: History::new(window, cx),
            ticked: Vec::new(),
            raw: Raw::new(window, cx),
            find: Find::new(window, cx),
            body,
            filter,
            shown: None,
            formatting: None,
            sends: 0,
            _subscription: subscription,
        }
    }
}

impl FindHost for HttpView {
    fn find_state(&self, side: Side) -> &Find {
        match side {
            Side::Request => &self.request_find,
            Side::Response => &self.response.find,
        }
    }

    fn find_state_mut(&mut self, side: Side) -> &mut Find {
        match side {
            Side::Request => &mut self.request_find,
            Side::Response => &mut self.response.find,
        }
    }

    /// The request's bar opens over any pane and counts nothing outside the body editor.
    fn findable(&self, side: Side) -> bool {
        side == Side::Request
            || matches!(
                self.core.state.response_pane,
                ResponsePane::Body | ResponsePane::Raw
            )
    }

    fn find_targets(&self, side: Side) -> Vec<Entity<Editor>> {
        let state = &self.core.state;
        match side {
            Side::Request => {
                let typed = state.request_pane == RequestPane::Body
                    && matches!(state.body_mode, BodyMode::Raw | BodyMode::Code);
                typed
                    .then(|| self.editors.body.clone())
                    .into_iter()
                    .collect()
            }
            Side::Response => match state.response_pane {
                ResponsePane::Body => vec![self.response.body_editor()],
                ResponsePane::Raw => self.response.raw.editors(),
                _ => Vec::new(),
            },
        }
    }

    fn find_editors(&self, side: Side) -> Vec<Entity<Editor>> {
        match side {
            Side::Request => vec![self.editors.body.clone()],
            Side::Response => {
                let mut editors = self.response.raw.editors();
                editors.push(self.response.body_editor());
                editors
            }
        }
    }
}

impl ResponseArea {
    pub(super) fn body_editor(&self) -> Entity<Editor> {
        self.body.clone()
    }
}

/// The response on screen, held without copying its body per render.
enum Shown {
    Live(Rc<Response>),
    Viewed(Rc<ResponseHistorySnapshot>),
}

impl Deref for Shown {
    type Target = Response;

    fn deref(&self) -> &Response {
        match self {
            Self::Live(response) => response,
            Self::Viewed(snapshot) => &snapshot.response,
        }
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
        self.response.history.show_live();
        cx.notify();
    }

    fn sync_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = (
            self.response.sends,
            self.core.state.response_view,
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
        self.response.formatting = None;
        if response.body.len() <= INLINE_BYTES {
            let formatted = pretty(&response.body);
            self.show_body(&response.body, formatted, view, window, cx);
            return;
        }
        // Pretty waits for its text behind the indicator; Raw shows the body at once and takes
        // the language when the pass lands.
        let early = match view {
            ResponseView::Pretty => String::new(),
            ResponseView::Raw => response.body.clone(),
        };
        self.show_body(&early, None, view, window, cx);
        let body = response.body.clone();
        let job = kira_core::background::spawn(cx, async move {
            let formatted = pretty(&body);
            (body, formatted)
        });
        self.response.formatting = Some(cx.spawn_in(window, async move |this, cx| {
            let (body, formatted) = job.await;
            this.update_in(cx, |this, window, cx| {
                this.response.formatting = None;
                this.show_body(&body, formatted, view, window, cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Hands the editor the text `view` shows and the language the body was found to be.
    fn show_body(
        &self,
        body: &str,
        formatted: Option<(EditorLanguage, String)>,
        view: ResponseView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = formatted
            .as_ref()
            .map_or(EditorLanguage::Text, |(language, _)| *language);
        let text = match formatted {
            Some((_, text)) if view == ResponseView::Pretty => text,
            _ => body.to_owned(),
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
        let shown = match self.core.state.response_view {
            ResponseView::Pretty => "pretty",
            ResponseView::Raw => "raw",
        };
        let view = cx.weak_entity();
        let views = segmented(
            "http-response-view",
            "http-response-view",
            vec![
                ("pretty", t(cx, studio::HTTP_VIEW_PRETTY_LABEL, &[])),
                ("raw", t(cx, common::RAW_LABEL, &[])),
            ],
            shown,
            ToggleVariant::Outline,
            move |picked, window, cx| {
                if picked == shown {
                    return;
                }
                let next = if picked == "raw" {
                    ResponseView::Raw
                } else {
                    ResponseView::Pretty
                };
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| state.response_view = next);
                })
                .ok();
            },
        );
        vec![
            status_chip("http-status", response.status, status, cx),
            div().flex_1().into_any_element(),
            mark(
                "http-elapsed",
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(elapsed)),
            )
            .into_any_element(),
            mark(
                "http-body-bytes",
                div()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(format::bytes(response.body_bytes as f64))),
            )
            .into_any_element(),
            views,
        ]
    }

    pub(super) fn response_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_body(window, cx);
        self.follow_history(self.response.sends, cx);
        let response = self.shown_response();
        let pane = match self.core.state.response_pane {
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
            ToggleVariant::Default,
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
        );
        let mut bar = toolbar();
        match &response {
            Some(response) => bar = bar.children(self.status_row(response, cx)),
            None => bar = bar.child(spacer()),
        }
        bar = bar
            .children(self.find_toggle(Side::Response, "http-find-toggle", cx))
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
            (None, _) => self.empty_answer(cx),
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
                        .pad(Space::S3)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(note)),
                )
                .into_any_element()
            }
            (Some(_), _)
                if self.response.formatting.is_some()
                    && self.core.state.response_view == ResponseView::Pretty =>
            {
                let label = t(cx, studio::HTTP_RESPONSE_FORMATTING_LOADING, &[]);
                inline_state(InlineKind::Loading)
                    .marked("http-response-formatting")
                    .child(text(label))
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
            column = column.child(
                alert(AlertVariant::Error)
                    .strip(true)
                    .testid("http-send-error")
                    .child(text(error)),
            );
        }
        column = column.child(bar);
        column = column.children(self.find_bar(Side::Response, cx));
        column = column.children(self.history_notes(cx));
        if let Some(response) = &response {
            if response.body_truncated {
                let size = format::bytes(response.body_bytes as f64);
                let note = t(
                    cx,
                    studio::HTTP_RESPONSE_TRUNCATED_DESCRIPTION,
                    &[("size", size.into())],
                );
                column = column.child(
                    alert(AlertVariant::Warn)
                        .strip(true)
                        .testid("http-body-truncated")
                        .child(text(note)),
                );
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
                        .pad_x(Space::S3)
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(caption)),
                ));
            }
        }
        column = column.child(div().flex_1().min_h_0().child(content));
        mark("http-response-pane", column).into_any_element()
    }

    /// The viewed history entry's response, else the live one.
    fn shown_response(&self) -> Option<Shown> {
        match &self.response.history.viewing {
            Some(snapshot) => Some(Shown::Viewed(snapshot.clone())),
            None => self.run.response.clone().map(Shown::Live),
        }
    }

    /// What a viewed history entry says about itself.
    fn history_notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(snapshot) = &self.response.history.viewing else {
            return Vec::new();
        };
        let strip = |testid: &'static str, variant: AlertVariant, message: String| {
            alert(variant)
                .strip(true)
                .testid(testid)
                .child(text(message))
        };
        let note = |testid, variant, message| strip(testid, variant, message).into_any_element();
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
            strip("http-history-band", AlertVariant::Info, viewing)
                .action(button)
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
        let mut column =
            div()
                .flex()
                .flex_col()
                .size_full()
                .min_h_0()
                .child(div().flex_none().child(search_field(
                    "http-response-headers-filter",
                    &self.response.filter,
                    t(cx, studio::HTTP_RESPONSE_HEADERS_FILTER_PLACEHOLDER, &[]),
                    t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
                )));
        if !query.is_empty() {
            let args = [
                ("shown", Arg::from(shown.len() as i64)),
                ("count", Arg::from(response.headers.len() as i64)),
            ];
            let count = t(cx, studio::HTTP_RESPONSE_HEADERS_COUNT_STATUS, &args);
            column = column.child(mark(
                "http-response-headers-count",
                div()
                    .pad_x(Space::S3)
                    .text_color(colours::FG_SUBTLE.hsla())
                    .child(text(count)),
            ));
        }
        let rows = shown.into_iter().map(|h| {
            mark(
                "response-header-row",
                div()
                    .flex()
                    .gap_by(Space::S3)
                    .text_scale(TextSize::Sm)
                    .font_data()
                    .child(
                        div()
                            .flex_none()
                            .min_wide(Width::W40)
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
                .pad(Space::S3)
                .children(rows)
                .thumbs(),
        );
        mark("http-response-headers", column).into_any_element()
    }
}

//! The raw editor: the request as HTTP/1.1 text, read back onto the tab on Apply.

use crate::request::RequestView as _;
use std::time::Duration;

use gpui::{
    App, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    WeakEntity, Window, div, px,
};
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_editor::{Editor, EditorEvent, EditorOptions};
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::request::BodyMode;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::DialogSize;
use kira_ui::tokens::{colours, lengths};

use super::dialogs::{Frame, PREVIEW_DELAY_MS, show, warning_list};
use super::view::HttpView;
use crate::raw_text::{self, ParseError, Parsed};

/// What the editor was opened over.
pub(super) struct RawSource {
    pub view: WeakEntity<HttpView>,
    pub text: String,
    pub mode: BodyMode,
    pub url: String,
}

pub(super) fn open_edit_raw(key: &str, source: RawSource, window: &mut Window, cx: &mut App) {
    show(
        key,
        |frame, window, cx| EditRawDialog::new(frame, source, window, cx),
        window,
        cx,
    );
}

struct EditRawDialog {
    frame: Frame,
    source: RawSource,
    editor: Entity<Editor>,
    /// The preview, read when the text pauses rather than per draw.
    parsed: Result<Parsed, ParseError>,
    preview: Debounce<Self>,
    _subscription: Subscription,
}

impl EditRawDialog {
    fn new(frame: Frame, source: RawSource, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = EditorOptions {
            label: t(cx, studio::API_EDIT_RAW_TITLE, &[]).into(),
            ..EditorOptions::default()
        };
        let editor = Editor::new(options, source.text.clone(), window, cx);
        let subscription = cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| {
            if matches!(event, EditorEvent::Changed) {
                this.preview.call(cx, |this, cx| {
                    let body = this.editor.read(cx).text(cx);
                    this.parsed = raw_text::parse(&body, &this.source.url);
                    cx.notify();
                });
                cx.notify();
            }
        });
        Self {
            frame,
            parsed: raw_text::parse(&source.text, &source.url),
            source,
            editor,
            preview: Debounce::new(Duration::from_millis(PREVIEW_DELAY_MS)),
            _subscription: subscription,
        }
    }

    /// Patches the tab it was opened over; text that does not parse leaves the dialog open.
    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.editor.read(cx).text(cx);
        let parsed = match raw_text::parse(&body, &self.source.url) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.parsed = Err(error);
                cx.notify();
                return;
            }
        };
        self.source
            .view
            .update(cx, |view, cx| {
                view.change(window, cx, |state| {
                    let Parsed {
                        method,
                        url,
                        headers,
                        body_mode,
                        body,
                        code,
                        code_language,
                        warnings: _,
                    } = parsed;
                    state.method = method.to_owned();
                    state.url = url;
                    state.headers = raw_text::merge_headers(&state.headers, &headers);
                    state.body_mode = body_mode;
                    state.body = body;
                    state.code = code;
                    state.code_language = code_language.to_owned();
                });
            })
            .ok();
        self.frame.close(window, cx);
    }
}

impl Render for EditRawDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dirty = self.editor.read(cx).text(cx) != self.source.text.as_str();
        let failed = self.parsed.is_err();
        let title = t(cx, studio::API_EDIT_RAW_TITLE, &[]);
        let args = [("variables", Arg::from("{{variables}}"))];
        let hint = t(cx, studio::API_EDIT_RAW_HINT, &args);
        let mut view = self
            .frame
            .dialog("edit-raw-dialog", title, cx)
            .size(DialogSize::Xl)
            .dirty(dirty)
            .body(mark(
                "edit-raw-hint",
                div().text_color(colours::FG_MUTED.hsla()).child(text(hint)),
            ))
            .body(mark(
                "edit-raw-textarea",
                div()
                    .h(px(320.0))
                    .mt(px(lengths::S_2))
                    .child(self.editor.clone()),
            ));
        match &self.parsed {
            Err(error) => {
                let message = t(cx, error.message, &error.params);
                view = view.body(mark(
                    "edit-raw-error",
                    div().child(alert(AlertVariant::Error).child(text(message))),
                ));
            }
            Ok(parsed) => {
                if parsed.body_mode != self.source.mode {
                    let args = [
                        ("from", Arg::from(self.source.mode.name())),
                        ("to", Arg::from(parsed.body_mode.name())),
                    ];
                    let message = t(cx, studio::API_EDIT_RAW_MODE_CHANGED_BODY, &args);
                    view = view.body(mark(
                        "edit-raw-mode-changed",
                        div().child(alert(AlertVariant::Warn).child(text(message))),
                    ));
                }
                if !parsed.warnings.is_empty() {
                    view = view.body(warning_list(
                        "edit-raw-warnings",
                        "edit-raw-warning",
                        &parsed.warnings,
                        cx,
                    ));
                }
            }
        }
        let this = cx.weak_entity();
        view.footer(
            action_button("edit-raw-apply")
                .label(t(cx, common::ACTION_APPLY_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .disabled(failed)
                .on_press(move |window, cx| {
                    this.update(cx, |this, cx| this.apply(window, cx)).ok();
                }),
        )
    }
}

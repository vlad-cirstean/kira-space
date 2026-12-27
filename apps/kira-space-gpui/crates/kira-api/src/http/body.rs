//! The body pane: mode choice, the text editor of raw, JSON and code bodies, and the file body.

use crate::request::RequestView as _;
use kira_ui::KiraStyle as _;
use kira_ui::Space;
use kira_ui::controls::close_button;
use kira_ui::controls::tool_button;
use kira_ui::controls::{error_alert, inked, muted};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::style::TextSize;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement as _, ParentElement as _, SharedString, Styled as _, Subscription, Window, div,
};
use gpui_component::IndexPath;
use gpui_component::select::{SelectEvent, SelectState};
use kira_core::text::t;
use kira_editor::{Editor, EditorEvent, EditorLanguage as Language, EditorOptions};
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::request::{BodyMode, HttpState, default_content_type};
use kira_studio::beautify;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{Pick, ToggleVariant, pick_select};
use kira_ui::mark::mark;
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::panel::toolbar;
use kira_ui::tokens::colours;

use super::pane::tipped_segmented;
use super::view::HttpView;
use crate::request::{BodySource, SharedScope};

const CODE_LANGUAGES: [(&str, &str); 3] = [
    ("javascript", "JavaScript"),
    ("html", "HTML"),
    ("xml", "XML"),
];

fn language_picks() -> Vec<Pick> {
    let pick = |&(value, label): &(&'static str, &'static str)| Pick {
        value: value.into(),
        label: label.into(),
        disabled: false,
    };
    CODE_LANGUAGES.iter().map(pick).collect()
}

fn language_row(code_language: &str) -> Option<IndexPath> {
    CODE_LANGUAGES
        .iter()
        .position(|l| l.0 == code_language)
        .map(|at| IndexPath::default().row(at))
}

pub(super) struct Editors {
    pub languages: Entity<SelectState<Vec<Pick>>>,
    pub body: Entity<Editor>,
    shown: String,
    language: Language,
    pub beautify_error: Option<SharedString>,
    _subscriptions: [Subscription; 2],
}

fn text_of_state(state: &HttpState) -> &str {
    match state.body_mode {
        BodyMode::Raw => &state.body,
        _ => &state.code,
    }
}

fn language_of(state: &HttpState) -> Language {
    match state.body_mode {
        BodyMode::Code => match state.code_language.as_str() {
            "json" => Language::Json,
            "javascript" => Language::JavaScript,
            _ => Language::Xml,
        },
        _ => Language::Text,
    }
}

impl Editors {
    pub(super) fn new(state: &HttpState, window: &mut Window, cx: &mut Context<HttpView>) -> Self {
        let text = text_of_state(state).to_owned();
        let language = language_of(state);
        let options = EditorOptions {
            language,
            label: t(cx, common::BODY_LABEL, &[]).into(),
            flush: true,
            auto_close: true,
            ..EditorOptions::default()
        };
        let initial = text.clone();
        let body = Editor::new(options, initial, window, cx);
        let subscription = cx.subscribe_in(&body, window, |view, editor, event, window, cx| {
            if matches!(event, EditorEvent::Changed) {
                let value = editor.read(cx).text(cx).to_string();
                view.editors.shown.clone_from(&value);
                view.editors.beautify_error = None;
                view.change(window, cx, |state| match state.body_mode {
                    BodyMode::Raw => state.body = value,
                    _ => state.code = value,
                });
            }
        });
        let row = language_row(&state.code_language);
        let languages = cx.new(|cx| SelectState::new(language_picks(), row, window, cx));
        let picked = cx.subscribe_in(
            &languages,
            window,
            |view, languages, _: &SelectEvent<Vec<Pick>>, window, cx| {
                let Some(language) = languages.read(cx).selected_value().cloned() else {
                    return;
                };
                view.change(window, cx, |state| {
                    state.code_language = language.to_string();
                });
            },
        );
        Self {
            languages,
            body,
            shown: text,
            language,
            beautify_error: None,
            _subscriptions: [subscription, picked],
        }
    }

    pub(super) fn sync(
        &mut self,
        state: &HttpState,
        scope: &SharedScope,
        window: &mut Window,
        cx: &mut Context<HttpView>,
    ) {
        let next = text_of_state(state);
        let language = language_of(state);
        if language != self.language {
            self.language = language;
            self.body.update(cx, |e, cx| e.set_language(language, cx));
            self.scope_changed(scope, cx);
        }
        let row = language_row(&state.code_language);
        if self.languages.read(cx).selected_index(cx) != row {
            self.languages
                .update(cx, |l, cx| l.set_selected_index(row, window, cx));
        }
        if next != self.shown {
            next.clone_into(&mut self.shown);
            let next = next.to_owned();
            self.body.update(cx, |e, cx| e.set_text(&next, window, cx));
        }
    }

    pub(super) fn scope_changed(&self, scope: &SharedScope, cx: &mut Context<HttpView>) {
        let source = Rc::new(BodySource::new(scope, cx));
        let tints = BodySource::tints(scope.clone());
        self.body.update(cx, |e, cx| {
            e.set_completions(source.clone(), cx);
            e.set_hover(source, cx);
            e.set_tints(tints, cx);
        });
    }
}

/// The web offers JSON as a mode of its own: code mode in that language.
fn mode_value(state: &HttpState) -> &'static str {
    match state.body_mode {
        BodyMode::Code if state.code_language == "json" => "json",
        mode => mode.name(),
    }
}

fn pick_mode(state: &mut HttpState, value: &str) {
    if value == "json" {
        state.body_mode = BodyMode::Code;
        "json".clone_into(&mut state.code_language);
        return;
    }
    state.body_mode = BodyMode::parse(value);
    if state.body_mode == BodyMode::Code && state.code_language == "json" {
        "javascript".clone_into(&mut state.code_language);
    }
}

impl HttpView {
    pub(super) fn beautify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.core.state.code.clone();
        let out = match self.core.state.code_language.as_str() {
            "json" => beautify::json(&source, beautify::Mode::Indented),
            "xml" => beautify::xml(&source, beautify::Mode::Indented),
            _ => return,
        };
        match out {
            Ok(next) => {
                self.editors.beautify_error = None;
                self.change(window, cx, |state| state.code = next);
            }
            Err(reason) => {
                let params: Vec<_> = reason
                    .params
                    .iter()
                    .map(|(name, value)| (*name, value.clone()))
                    .collect();
                self.editors.beautify_error = Some(t(cx, reason.message, &params).into());
                cx.notify();
            }
        }
    }

    fn content_type_caption(&self, cx: &mut Context<Self>) -> Option<SharedString> {
        const HEADER: &str = "Content-Type";
        let state = &self.core.state;
        let user = state.user_content_type().unwrap_or_default();
        let user = user.trim();
        let (message, kind) = if !user.is_empty() {
            (studio::HTTP_BODY_CONTENT_TYPE_FROM_HEADER_STATUS, user)
        } else {
            match state.body_mode {
                BodyMode::None => return None,
                BodyMode::File => (studio::HTTP_BODY_CONTENT_TYPE_BINARY_STATUS, ""),
                mode => (
                    studio::HTTP_BODY_CONTENT_TYPE_AUTO_STATUS,
                    default_content_type(mode, &state.code_language),
                ),
            }
        };
        let args = [("header", HEADER.into()), ("type", kind.into())];
        Some(t(cx, message, &args).into())
    }

    pub(super) fn body_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.core.state;
        let mode = state.body_mode;
        let item = |value: &'static str, label| (value, t(cx, label, &[]));
        let items = vec![
            item("none", common::STATE_NONE_OPTION),
            item("formdata", studio::HTTP_BODY_MODE_FORMDATA_LABEL),
            item("urlencoded", studio::HTTP_BODY_MODE_URLENCODED_LABEL),
            item("raw", common::RAW_LABEL),
            item("json", common::COPY_FORMAT_JSON_LABEL),
            item("code", common::CODE_LABEL),
            item("file", studio::HTTP_BODY_MODE_FILE_LABEL),
        ];
        let tips = [
            studio::HTTP_BODY_MODE_NONE_TOOLTIP,
            studio::HTTP_BODY_MODE_FORMDATA_TOOLTIP,
            studio::HTTP_BODY_MODE_URLENCODED_TOOLTIP,
            common::PLAIN_TEXT_LABEL,
            studio::HTTP_BODY_MODE_JSON_TOOLTIP,
            studio::HTTP_BODY_MODE_CODE_TOOLTIP,
            studio::HTTP_BODY_MODE_FILE_TOOLTIP,
        ];
        let tips = tips.map(|tip| t(cx, tip, &[]).into()).to_vec();
        let view = cx.weak_entity();
        let shown = mode_value(state);
        let group = tipped_segmented(
            "http-body-mode",
            "http-body-mode",
            items,
            tips,
            shown,
            ToggleVariant::Outline,
            move |picked, window, cx| {
                if picked == shown {
                    return;
                }
                view.update(cx, |view, cx| {
                    view.change(window, cx, |state| pick_mode(state, picked));
                })
                .ok();
            },
        );
        let mut bar = toolbar().child(group);
        if shown == "code" {
            bar = bar.child(
                pick_select(
                    "http-body-code-language",
                    &self.editors.languages,
                    t(cx, studio::HTTP_BODY_CODE_LANGUAGE_LABEL, &[]),
                    &language_picks(),
                    cx,
                )
                .hug(),
            );
        }
        if mode == BodyMode::Code && matches!(state.code_language.as_str(), "json" | "xml") {
            let view = cx.weak_entity();
            let beautify = tool_button(
                "http-body-beautify",
                "expand-all",
                t(cx, studio::API_COMMON_BEAUTIFY_LABEL, &[]),
            )
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.beautify(window, cx)).ok();
            });
            bar = bar.end(beautify);
        }
        let caption = self.content_type_caption(cx).map(|caption| {
            let line = inked(colours::FG_SUBTLE, caption)
                .text_scale(TextSize::Sm)
                .pad_x(Space::S3)
                .pb(Space::S2.px());
            mark("http-body-content-type-caption", line)
        });
        let content = match mode {
            BodyMode::None => div().flex_1().into_any_element(),
            BodyMode::Formdata => self.scrolled("http-formdata-scroll", &self.tables.form_data),
            BodyMode::Urlencoded => {
                self.scrolled("http-urlencoded-scroll", &self.tables.url_encoded)
            }
            BodyMode::File => self.binary_body(cx),
            _ => div()
                .flex_1()
                .min_h_0()
                .child(self.editors.body.clone())
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(bar)
            .children(caption)
            .children(
                error_alert(
                    "http-body-beautify-error",
                    self.editors.beautify_error.clone(),
                )
                .strip(),
            )
            .child(content)
            .into_any_element()
    }

    fn binary_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let (choose, clear) = (cx.weak_entity(), cx.weak_entity());
        let file = self.core.state.binary_file.as_ref();
        let cell = FileCell {
            choose: "http-binary-choose-file",
            caption: "http-binary-file-caption",
            caption_id: "http-binary-caption".into(),
            clear: "http-binary-clear-file",
            gap: Space::S3,
            fixed_caption: false,
        };
        let row = cell
            .row(
                file.map(|f| (f.name.as_str(), f.size, f.path.as_str())),
                move |window, cx| {
                    choose
                        .update(cx, |view, cx| view.choose_binary_file(window, cx))
                        .ok();
                },
                move |window, cx| {
                    clear
                        .update(cx, |view, cx| {
                            view.change(window, cx, |state| state.binary_file = None);
                        })
                        .ok();
                },
                cx,
            )
            .pad(Space::S3);
        div().flex_1().child(row).into_any_element()
    }
}

/// A file slot: its choose button, then the chosen file's name with the path as tooltip and a
/// button that clears it.
pub(super) struct FileCell {
    pub choose: &'static str,
    pub caption: &'static str,
    pub caption_id: SharedString,
    pub clear: &'static str,
    pub gap: Space,
    /// The caption keeps its width in a narrow cell.
    pub fixed_caption: bool,
}

impl FileCell {
    /// `file` is the chosen one's name, size and path.
    pub(super) fn row(
        self,
        file: Option<(&str, i64, &str)>,
        on_choose: impl Fn(&mut Window, &mut App) + 'static,
        on_clear: impl Fn(&mut Window, &mut App) + 'static,
        cx: &App,
    ) -> Div {
        let mut row = div().flex().items_center().gap_by(self.gap).child(
            action_button(self.choose)
                .icon("folder-opened")
                .label(t(cx, studio::HTTP_BODY_CHOOSE_FILE_LABEL, &[]))
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .on_press(on_choose),
        );
        if let Some((name, size, path)) = file {
            let path = SharedString::from(path.to_owned());
            let mut caption = muted(file_caption(name, size))
                .id(self.caption_id)
                .delayed_tooltip(tooltip_of(tooltip_card(path)));
            if self.fixed_caption {
                caption = caption.flex_none();
            }
            row = row.child(mark(self.caption, caption)).child(
                close_button(self.clear, t(cx, studio::HTTP_BODY_CLEAR_FILE_LABEL, &[]))
                    .on_press(on_clear),
            );
        }
        row
    }
}

/// A size of zero is unknown: an imported file body carries none.
fn file_caption(name: &str, size: i64) -> String {
    if size > 0 {
        format!("{name} ({})", format::bytes(size as f64))
    } else {
        name.to_owned()
    }
}

//! One step of a proof: its description, its read-only query and its result.

use std::rc::Rc;
use std::sync::Arc;

use base64::Engine as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ObjectFit, ParentElement as _, Pixels, Point, Render, RenderImage,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Window, div, img,
    px,
};
use kira_core::view::overlays::open_menu;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_grid::{GridMarks, GridView};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_markdown::{Fit, Flavour, Markdown, MarkdownEvent};
use kira_query::client;
use kira_query::error::error_text;
use kira_studio::pending::{Pending, RowIndex};
use kira_ui::controls::{badge, empty_state};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::bridge::{PROOF_SERVICE_STEP, ProofStepArgs};
use kira_wire::proof::StepDetail;

use super::page;
use crate::doc_list::{self, Doc, DocList, ListState, copy_document_menu};
use crate::grid::source::{Meta, PageSource, column_order};
use crate::view::say;

const QUERY_MAX_HEIGHT: f32 = 240.0;
const QUERY_LINE: f32 = 18.0;

enum Body {
    Grid(Entity<GridView>),
    Documents(Rc<Vec<Doc>>, ListState),
    Entries(Vec<(String, String)>),
    Markdown(Entity<Markdown>),
    Image(Arc<RenderImage>, f32, f32),
    BadImage,
    Invalid(Message),
}

pub(super) struct StepView {
    key: String,
    step: Option<Result<StepDetail, String>>,
    editor: Option<Entity<Editor>>,
    body: Option<Body>,
    ready: bool,
    _subscriptions: Vec<Subscription>,
}

fn language(name: &str) -> EditorLanguage {
    match name {
        "sql" => EditorLanguage::Sql,
        "json" => EditorLanguage::Json,
        _ => EditorLanguage::Text,
    }
}

pub(super) fn step_icon(view: &str) -> &'static str {
    match view {
        "document" => "json",
        "keyvalue" => "symbol-key",
        "markdown" => "markdown",
        "image" => "file-media",
        _ => "table",
    }
}

impl StepView {
    pub(super) fn new(session: &str, rev: i64, ordinal: i64, cx: &mut Context<Self>) -> Self {
        let args = ProofStepArgs {
            session_id: session.to_owned(),
            rev,
            ordinal,
        };
        let call = client::call(PROOF_SERVICE_STEP, (args,), cx);
        cx.spawn(async move |this, cx| {
            let step = call.wait().await.map_err(|e| error_text(&e));
            this.update(cx, |this, cx| {
                this.step = Some(step);
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            key: format!("proof:{session}:{rev}:{ordinal}"),
            step: None,
            editor: None,
            body: None,
            ready: false,
            _subscriptions: Vec::new(),
        }
    }

    fn build(&mut self, step: &StepDetail, window: &mut Window, cx: &mut Context<Self>) {
        if !step.query.is_empty() {
            let options = EditorOptions {
                language: language(&step.language),
                label: say(studio::CONSOLE_PLAN_ROOT_QUERY_LABEL, cx),
                readonly: true,
                soft_wrap: true,
                flush: true,
                ..EditorOptions::default()
            };
            let query = step.query.clone();
            self.editor = Some(Editor::new(options, query, window, cx));
        }
        let data = &step.data;
        let invalid = Body::Invalid(common::STATE_LOAD_FAILED_TITLE);
        let body =
            match step.view.as_str() {
                "markdown" => data["text"].as_str().map_or(invalid, |source| {
                    let description = step.description.clone();
                    let markdown =
                        cx.new(|_| Markdown::new("proof", description, Flavour::Proof, Fit::Pane));
                    self._subscriptions.push(cx.subscribe(
                        &markdown,
                        |this, _, event: &MarkdownEvent, cx| {
                            if *event == MarkdownEvent::Ready {
                                this.ready = true;
                                cx.notify();
                            }
                        },
                    ));
                    markdown.update(cx, |markdown, cx| {
                        markdown.set_text(source.to_owned(), window, cx);
                    });
                    Body::Markdown(markdown)
                }),
                "image" => image(step, cx),
                "document" => page::documents(data).map_or(invalid, |page| {
                    let mut list = ListState::new(true, cx);
                    list.nested_open = true;
                    Body::Documents(Rc::new(doc_list::docs_of(&page)), list)
                }),
                "keyvalue" => page::entries(data).map_or(invalid, Body::Entries),
                _ => page::table(data).map_or(invalid, |table| {
                    let order = column_order(&table, &[]);
                    let rows = RowIndex::new(Rc::new(table), None);
                    let source = PageSource::new(
                        Rc::new(rows),
                        order,
                        Pending::default(),
                        Meta::default(),
                        say(studio::COMMON_NO_ROWS_EMPTY, cx),
                    );
                    Body::Grid(cx.new(|_| {
                        GridView::new(Rc::new(source)).with_marks(GridMarks::CONSOLE_RESULT)
                    }))
                }),
            };
        self.ready = !matches!(body, Body::Markdown(_));
        self.body = Some(body);
    }

    fn result(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match &self.body {
            None => div().into_any_element(),
            Some(Body::Grid(grid)) => div().size_full().child(grid.clone()).into_any_element(),
            Some(Body::Markdown(markdown)) => {
                div().size_full().child(markdown.clone()).into_any_element()
            }
            Some(Body::Entries(entries)) => entry_rows(entries),
            Some(Body::Documents(docs, _)) if docs.is_empty() => {
                empty_state(say(studio::COMMON_NO_ROWS_EMPTY, cx))
                    .icon("table")
                    .fill(true)
                    .into_any_element()
            }
            Some(Body::Documents(docs, _)) => {
                let rows = (0..docs.len()).collect();
                doc_list::list(self, rows, cx)
            }
            Some(Body::Image(image, width, height)) => {
                let picture = img(gpui::ImageSource::Render(image.clone()))
                    .w(px(*width))
                    .h(px(*height))
                    .max_w_full()
                    .max_h_full()
                    .object_fit(ObjectFit::ScaleDown);
                let centred = div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(picture);
                mark("proof-image", centred).into_any_element()
            }
            Some(Body::BadImage) => mark(
                "proof-image-error",
                div().size_full().child(
                    empty_state(say(studio::PROOF_IMAGE_INVALID_TITLE, cx))
                        .icon("warning")
                        .fill(true),
                ),
            )
            .into_any_element(),
            Some(Body::Invalid(title)) => empty_state(say(*title, cx))
                .icon("warning")
                .fill(true)
                .into_any_element(),
        }
    }
}

fn entry_rows(entries: &[(String, String)]) -> AnyElement {
    let rows = entries.iter().enumerate().map(|(at, (field, value))| {
        let field = div()
            .w(px(200.0))
            .flex_none()
            .px_2()
            .text_color(colours::FG_MUTED.hsla())
            .child(text(field.clone()));
        let value = div().flex_1().min_w_0().px_2().child(text(value.clone()));
        let row = div()
            .flex()
            .py_1()
            .border_b_1()
            .border_color(colours::BORDER.hsla())
            .child(mark("record-cell", field))
            .child(mark("record-cell", value));
        mark("console-result-kv-row", row).data("row", at.to_string())
    });
    div()
        .id("proof-entries")
        .size_full()
        .overflow_y_scroll()
        .children(rows)
        .into_any_element()
}

/// `{format, base64, width, height}`, decoded here so that a broken picture says so.
fn image(step: &StepDetail, cx: &Context<StepView>) -> Body {
    let data = &step.data;
    let format = match data["format"].as_str() {
        Some("png") => ImageFormat::Png,
        Some("jpeg") => ImageFormat::Jpeg,
        Some("webp") => ImageFormat::Webp,
        Some("svg") => ImageFormat::Svg,
        _ => return Body::BadImage,
    };
    let decoded = data["base64"]
        .as_str()
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .and_then(|bytes| {
            Image::from_bytes(format, bytes)
                .to_image_data(cx.svg_renderer())
                .ok()
        });
    let Some(decoded) = decoded else {
        return Body::BadImage;
    };
    let size = |name: &str| data[name].as_f64().unwrap_or_default() as f32;
    Body::Image(decoded, size("width"), size("height"))
}

impl DocList for StepView {
    const ROW: &'static str = "console-result-doc-row";

    fn docs(&self) -> Option<Rc<Vec<Doc>>> {
        match &self.body {
            Some(Body::Documents(docs, _)) => Some(docs.clone()),
            _ => None,
        }
    }

    fn list_state(&self) -> Option<&ListState> {
        match &self.body {
            Some(Body::Documents(_, state)) => Some(state),
            _ => None,
        }
    }

    fn list_state_mut(&mut self) -> Option<&mut ListState> {
        match &mut self.body {
            Some(Body::Documents(_, state)) => Some(state),
            _ => None,
        }
    }

    fn open_row_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self
            .docs()
            .and_then(|docs| docs.get(row).map(|d| d.body.clone()))
        else {
            return;
        };
        if let Some(state) = self.list_state_mut() {
            state.selected = Some(row);
        }
        open_menu(window, at, vec![copy_document_menu(&doc, cx)], cx);
        cx.notify();
    }
}

impl Render for StepView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (step, failed) = match &self.step {
            Some(Ok(step)) => (Some(step.clone()), None),
            Some(Err(error)) => (None, Some(error.clone())),
            None => (None, None),
        };
        if self.body.is_none()
            && let Some(step) = &step
        {
            self.build(step, window, cx);
        }
        let mut column = div().size_full().flex().flex_col().min_h_0();
        match (&step, failed) {
            (Some(step), _) => {
                let source = badge("proof-step-source").child(text(step.source.clone()));
                let title = div().flex_1().min_w_0().child(mark(
                    "proof-step-description",
                    div().child(text(step.description.clone())),
                ));
                let header = div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .child(kira_ui::icon(step_icon(&step.view)))
                    .child(title)
                    .child(source);
                column = column.child(mark("proof-step-header", header));
                if let Some(editor) = &self.editor {
                    let lines = step.query.lines().count().max(1) as f32;
                    let height = (lines * QUERY_LINE + QUERY_LINE / 2.0).min(QUERY_MAX_HEIGHT);
                    column = column.child(mark(
                        "proof-step-query",
                        div()
                            .h(px(height))
                            .flex_none()
                            .overflow_hidden()
                            .child(editor.clone()),
                    ));
                }
                let result = div().flex_1().min_h_0().child(self.result(cx));
                column = column.child(mark("proof-step-result", result));
            }
            (None, Some(error)) => {
                self.ready = true;
                column = column.child(
                    empty_state(say(common::STATE_LOAD_FAILED_TITLE, cx))
                        .icon("warning")
                        .description(error)
                        .fill(true),
                );
            }
            (None, None) => {
                column = column.child(empty_state("").loading(true).fill(true));
            }
        }
        mark("proof-step", column)
            .data("ready", self.ready.to_string())
            .data("step-key", self.key.clone())
    }
}

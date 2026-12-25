//! One step of a proof: its description, its read-only query and its result.

use kira_ui::ThumbsOf as _;
use std::rc::Rc;
use std::sync::Arc;

use base64::Engine as _;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, Image, ImageFormat,
    InteractiveElement as _, IntoElement, MouseButton, ObjectFit, ParentElement as _, Pixels,
    Point, Render, RenderImage, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Window, div, img, point, px,
};
use kira_core::layout::LayoutStore;
use kira_core::timer::Debounce;
use kira_core::view::overlays::open_menu;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_grid::{GridEvent, GridMarks, GridView, Selection};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_markdown::{Fit, Flavour, Markdown, MarkdownEvent};
use kira_query::client;
use kira_query::error::error_text;
use kira_studio::page::TabularPage;
use kira_studio::pending::{Pending, RowIndex};
use kira_ui::controls::{badge, empty_state};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{mark, text};
use kira_wire::bridge::{PROOF_SERVICE_STEP, ProofStepArgs};
use kira_wire::proof::{StepDetail, ViewState};

use super::page;
use super::saved::{self, Saver, ViewStates};
use crate::celleditor::{self, CellPanel, PanelEvent, Selected};
use crate::doc_list::{self, Doc, DocList, ListState, copy_document_menu};
use crate::grid::source::{Meta, PageSource, column_order};
use crate::keyvalue::value_column;
use crate::result_grid;
use crate::view::say;

const QUERY_MAX_HEIGHT: f32 = 240.0;
const QUERY_LINE: f32 = 18.0;

type Entries = Rc<Vec<(String, String)>>;

enum Body {
    Grid(Entity<GridView>, Rc<TabularPage>),
    Documents(Rc<Vec<Doc>>, ListState),
    Entries {
        entries: Entries,
        scroll: ScrollHandle,
        selected: Option<usize>,
    },
    Markdown(Entity<Markdown>),
    Image(Arc<RenderImage>, f32, f32),
    BadImage,
    Invalid(Message),
}

pub(super) struct StepView {
    key: String,
    step: Option<Result<Rc<StepDetail>, String>>,
    states: Entity<ViewStates>,
    saver: Saver,
    persist: Debounce<StepView>,
    layout: Entity<LayoutStore>,
    editor: Option<Entity<Editor>>,
    body: Option<Body>,
    panel: Entity<CellPanel>,
    /// The cell the dock shows; `None` closes it.
    cell: Option<Selected>,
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

fn offset(handle: &ScrollHandle) -> (f64, f64) {
    let at = handle.offset();
    (-f64::from(f32::from(at.y)), -f64::from(f32::from(at.x)))
}

fn restore_offset(handle: &ScrollHandle, saved: &ViewState) {
    let at = |v: f64| -px(v as f32);
    handle.set_offset(point(
        at(saved.result_scroll_left),
        at(saved.result_scroll_top),
    ));
}

impl StepView {
    pub(super) fn new(
        session: &str,
        rev: i64,
        ordinal: i64,
        states: Entity<ViewStates>,
        layout: Entity<LayoutStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = ProofStepArgs {
            session_id: session.to_owned(),
            rev,
            ordinal,
        };
        let call = client::call(PROOF_SERVICE_STEP, (args,), cx);
        cx.spawn(async move |this, cx| {
            let step = call.wait().await.map(Rc::new).map_err(|e| error_text(&e));
            this.update(cx, |this, cx| {
                this.step = Some(step);
                cx.notify();
            })
            .ok();
        })
        .detach();
        let key = format!("proof:{session}:{rev}:{ordinal}");
        let panel = cx.new(|cx| CellPanel::new(key.clone(), true, window, cx));
        let subscriptions = vec![
            cx.observe(&states, |_, _, cx| cx.notify()),
            cx.observe(&layout, |_, _, cx| cx.notify()),
            cx.subscribe_in(&panel, window, |this, _, event, _, cx| {
                if matches!(event, PanelEvent::Close) {
                    this.close_cell(cx);
                }
            }),
        ];
        cx.on_release(|this, cx| this.saver.write(cx)).detach();
        Self {
            key,
            step: None,
            saver: Saver::new(session, rev, ordinal, states.clone()),
            persist: Debounce::new(saved::PERSIST_AFTER),
            states,
            layout,
            editor: None,
            body: None,
            panel,
            cell: None,
            ready: false,
            _subscriptions: subscriptions,
        }
    }

    fn build(
        &mut self,
        step: &StepDetail,
        saved: &ViewState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !step.query.is_empty() {
            let options = EditorOptions {
                language: language(&step.language),
                label: say(studio::CONSOLE_PLAN_ROOT_QUERY_LABEL, cx),
                readonly: true,
                soft_wrap: true,
                flush: true,
                ..EditorOptions::default()
            };
            let editor = Editor::new(options, step.query.clone(), window, cx);
            let top = px(saved.query_scroll_top as f32);
            editor.update(cx, |editor, cx| editor.set_scroll_top(top, cx));
            self._subscriptions
                .push(cx.observe(&editor, |_, _, cx| cx.notify()));
            self.editor = Some(editor);
        }
        let data = &step.data;
        let invalid = Body::Invalid(common::STATE_LOAD_FAILED_TITLE);
        let body = match step.view.as_str() {
            "markdown" => data["text"].as_str().map_or(invalid, |source| {
                self.markdown(source, &step.description, saved, window, cx)
            }),
            "image" => image(step, cx),
            "document" => page::documents(data).map_or(invalid, |page| {
                let docs = Rc::new(doc_list::docs_of(&page));
                let mut list = ListState::new(true, cx);
                list.nested_open = true;
                list.selected = saved.selected_row.and_then(|row| usize::try_from(row).ok());
                restore_offset(list.scroll.base_handle(), saved);
                Body::Documents(docs, list)
            }),
            "keyvalue" => page::entries(data).map_or(invalid, |entries| {
                let scroll = ScrollHandle::new();
                restore_offset(&scroll, saved);
                Body::Entries {
                    entries: Rc::new(entries),
                    scroll,
                    selected: saved.selected_row.and_then(|row| usize::try_from(row).ok()),
                }
            }),
            _ => page::table(data).map_or(invalid, |table| self.grid(table, saved, window, cx)),
        };
        self.ready = !matches!(body, Body::Markdown(_));
        self.body = Some(body);
        if self.ready {
            let now = self.view_state(saved.clone(), cx);
            self.saver.start(now);
        }
    }

    fn markdown(
        &mut self,
        source: &str,
        description: &str,
        saved: &ViewState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Body {
        let description = description.to_owned();
        let markdown = cx.new(|_| Markdown::new("proof", description, Flavour::Proof, Fit::Pane));
        let saved = saved.clone();
        self._subscriptions
            .push(
                cx.subscribe(&markdown, move |this, markdown, event, cx| match event {
                    MarkdownEvent::Ready if !this.ready => {
                        restore_offset(markdown.read(cx).scroll(), &saved);
                        this.ready = true;
                        let now = this.view_state(saved.clone(), cx);
                        this.saver.start(now);
                        cx.notify();
                    }
                    _ => cx.notify(),
                }),
            );
        markdown.update(cx, |markdown, cx| {
            markdown.set_text(source.to_owned(), window, cx);
        });
        Body::Markdown(markdown)
    }

    fn grid(
        &mut self,
        table: TabularPage,
        saved: &ViewState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Body {
        let table = Rc::new(table);
        let order = column_order(&table, &[]);
        let rows = RowIndex::new(table.clone(), None);
        let source = Rc::new(PageSource::new(
            Rc::new(rows),
            order,
            Pending::default(),
            Meta {
                unsorted: true,
                ..Meta::default()
            },
            say(studio::COMMON_NO_ROWS_EMPTY, cx),
        ));
        let grid = cx.new(|_| {
            GridView::new(source.clone())
                .with_marks(GridMarks::CONSOLE_RESULT)
                .ruled()
        });
        grid.update(cx, |grid, cx| {
            let widths = saved.column_widths.iter();
            grid.restore_widths(widths.map(|(k, w)| (k.clone().into(), *w)).collect());
            grid.set_source(source, cx);
            grid.restore_scroll(saved.result_scroll_top, saved.result_scroll_left, cx);
            let (rows, columns) = (grid.source().row_count(), grid.source().columns().len());
            let selection = saved.selection.as_ref();
            if let Some(selection) =
                selection.and_then(|s| saved::selection_restored(s, rows, columns))
            {
                grid.select(selection, cx);
            }
        });
        // Subscribed after the restore, which publishes no cell of its own.
        self._subscriptions.push(
            cx.subscribe_in(&grid, window, |this, _, event, window, cx| match *event {
                GridEvent::Menu { row, column, at } => {
                    this.cell_menu(row, column, at, window, cx);
                }
                GridEvent::HeaderMenu { column, at } => {
                    this.column_menu(column, at, window, cx);
                }
                GridEvent::Selection { .. } => this.selected_cell(cx),
                _ => cx.notify(),
            }),
        );
        if self.states.read(cx).shown.contains(&self.saver.ordinal()) {
            self.publish(&grid, &table, cx);
        }
        Body::Grid(grid, table)
    }

    /// What is on screen now, as it is saved; `kept` supplies what this kind of result has not.
    fn view_state(&self, mut kept: ViewState, cx: &Context<Self>) -> ViewState {
        if let Some(editor) = &self.editor {
            kept.query_scroll_top = f64::from(f32::from(editor.read(cx).scroll_top(cx)));
        }
        let scrolled = match &self.body {
            Some(Body::Grid(grid, _)) => {
                let grid = grid.read(cx);
                kept.selection = saved::selection_saved(grid.selection());
                let widths = grid.widths_set().iter();
                kept.column_widths = widths.map(|(k, w)| (k.to_string(), *w)).collect();
                Some(grid.scroll_offset())
            }
            Some(Body::Documents(docs, list)) => {
                kept.selected_row = list.selected.and_then(|row| i64::try_from(row).ok());
                let open = docs.iter().filter(|d| list.is_open(&d.id));
                kept.expanded = open.map(|d| d.id.clone()).collect();
                Some(offset(list.scroll.base_handle()))
            }
            Some(Body::Entries {
                scroll, selected, ..
            }) => {
                kept.selected_row = selected.and_then(|row| i64::try_from(row).ok());
                Some(offset(scroll))
            }
            Some(Body::Markdown(markdown)) => Some(offset(markdown.read(cx).scroll())),
            _ => None,
        };
        if let Some((top, left)) = scrolled {
            kept.result_scroll_top = top.round();
            kept.result_scroll_left = left.round();
        }
        kept
    }

    /// Takes a changed view, to write once it rests.
    fn keep(&mut self, cx: &mut Context<Self>) {
        if !self.ready {
            return;
        }
        let Some(kept) = self.states.read(cx).step(self.saver.ordinal()) else {
            return;
        };
        let now = self.view_state(kept, cx);
        if self.saver.take(now, cx) {
            self.persist.call(cx, |this, cx| this.saver.write(cx));
        }
    }

    /// A click on a cell publishes it; rows and columns leave the last one shown.
    fn selected_cell(&mut self, cx: &mut Context<Self>) {
        if let Some(Body::Grid(grid, table)) = &self.body {
            let (grid, table) = (grid.clone(), table.clone());
            self.publish(&grid, &table, cx);
        }
        cx.notify();
    }

    fn publish(
        &mut self,
        grid: &Entity<GridView>,
        table: &Rc<TabularPage>,
        cx: &mut Context<Self>,
    ) {
        let grid = grid.read(cx);
        if let Selection::Cells { anchor, head } = grid.selection()
            && anchor == head
            && let Ok(row) = usize::try_from(grid.source().record(head.row))
        {
            self.cell = result_grid::cell_at("", "", table, row, head.column);
            let ordinal = self.saver.ordinal();
            self.states.update(cx, |states, _| {
                states.shown.insert(ordinal);
            });
        }
    }

    fn close_cell(&mut self, cx: &mut Context<Self>) {
        self.cell = None;
        let ordinal = self.saver.ordinal();
        self.states.update(cx, |states, _| {
            states.shown.remove(&ordinal);
        });
        match &mut self.body {
            Some(Body::Grid(grid, _)) => {
                grid.update(cx, |grid, cx| grid.select(Selection::None, cx));
            }
            Some(Body::Entries { selected, .. }) => *selected = None,
            _ => {}
        }
        cx.notify();
    }

    fn cell_menu(
        &mut self,
        row: u64,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Body::Grid(grid, table)) = &self.body {
            let items = result_grid::cell_items(grid, table, row, column, cx);
            open_menu(window, at, items, cx);
        }
    }

    fn column_menu(
        &mut self,
        column: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Body::Grid(grid, table)) = &self.body
            && let Some(items) = result_grid::column_items(grid, table, column, cx)
        {
            open_menu(window, at, items, cx);
        }
    }

    fn select_entry(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(Body::Entries {
            entries, selected, ..
        }) = &mut self.body
        else {
            return;
        };
        *selected = Some(row);
        if let Some((field, value)) = entries.get(row) {
            let name = if field.is_empty() { "value" } else { field };
            let described = value_column(name.to_owned(), "text".to_owned());
            let value = Some(value.clone());
            self.cell = Some(Selected::of("", "", entries, (row, 0), &described, value));
        }
        cx.notify();
    }

    fn entry_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Body::Entries { entries, .. }) = &self.body else {
            return;
        };
        let entries = entries.clone();
        let rows = (0..entries.len()).collect();
        let pair = Rc::new(move |at: usize| entries.get(at).cloned().unwrap_or_default());
        self.select_entry(row, cx);
        let items = result_grid::entry_items(pair, rows, row, cx);
        open_menu(window, at, items, cx);
    }

    fn entry_rows(
        entries: &Entries,
        scroll: &ScrollHandle,
        selected: Option<usize>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let rows = entries.iter().enumerate().map(|(at, (field, value))| {
            let field = div()
                .w(px(200.0))
                .flex_none()
                .px_2()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(field.clone()));
            let value = div().flex_1().min_w_0().px_2().child(text(value.clone()));
            let row = div()
                .id(("proof-entry", at))
                .flex()
                .py_1()
                .border_b_1()
                .border_color(colours::BORDER.hsla())
                .aria_selected(selected == Some(at))
                .when(selected == Some(at), |el| el.bg(colours::SELECT.hsla()))
                .on_click(cx.listener(move |this, _, _, cx| this.select_entry(at, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.entry_menu(at, event.position, window, cx);
                    }),
                )
                .child(mark("record-cell", field))
                .child(mark("record-cell", value));
            mark("console-result-kv-row", row).data("row", at.to_string())
        });
        div()
            .id("proof-entries")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .children(rows)
            .thumbs_of(scroll)
            .into_any_element()
    }

    fn result(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match &self.body {
            None => div().into_any_element(),
            Some(Body::Grid(grid, _)) => result_grid::framed(grid, cx).into_any_element(),
            Some(Body::Markdown(markdown)) => {
                div().size_full().child(markdown.clone()).into_any_element()
            }
            Some(Body::Entries {
                entries,
                scroll,
                selected,
            }) => Self::entry_rows(entries, scroll, *selected, cx),
            Some(Body::Documents(docs, _)) if docs.is_empty() => {
                empty_state(say(studio::COMMON_NO_ROWS_EMPTY, cx))
                    .icon("table")
                    .fill(true)
                    .into_any_element()
            }
            Some(Body::Documents(docs, _)) => {
                let rows = (0..docs.len()).collect();
                div()
                    .size_full()
                    .p(px(lengths::S_2))
                    .child(doc_list::list(self, rows, cx))
                    .into_any_element()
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
        let (step, mut failed) = match &self.step {
            Some(Ok(step)) => (Some(step.clone()), None),
            Some(Err(error)) => (None, Some(error.clone())),
            None => (None, None),
        };
        let states = self.states.read(cx);
        let saved = states.step(self.saver.ordinal());
        if states.failed {
            failed = Some(String::new());
        }
        let step = step.filter(|_| failed.is_none() && saved.is_some());
        if self.body.is_none()
            && let (Some(step), Some(saved)) = (&step, &saved)
        {
            self.build(step, saved, window, cx);
        }
        self.keep(cx);
        let cell = self.cell.clone();
        self.panel
            .update(cx, |panel, cx| panel.show(cell, window, cx));
        let mut column = div().size_full().flex().flex_col().min_h_0();
        match (&step, failed) {
            (Some(step), _) => {
                let source = badge("proof-step-source").child(text(step.source.clone()));
                let title = div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(lengths::CONTROL_H_LG))
                    .text_scale(TextSize::Lg)
                    .font_weight(FontWeight::MEDIUM)
                    .child(mark(
                        "proof-step-description",
                        div().child(text(step.description.clone())),
                    ));
                let line = || {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(lengths::CONTROL_H_LG))
                };
                let header = div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .child(
                        line()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(kira_ui::icon(step_icon(&step.view)).size(16.0)),
                    )
                    .child(title)
                    .child(line().child(source));
                column = column.child(mark("proof-step-header", header));
                if let Some(editor) = &self.editor {
                    let lines = step.query.lines().count().max(1) as f32;
                    // The editor's lines between the web editor's 8 px paddings.
                    let pad = lengths::S_4;
                    let height = (lines * QUERY_LINE + 2.0 * pad).min(QUERY_MAX_HEIGHT);
                    column = column.child(mark(
                        "proof-step-query",
                        div()
                            .h(px(height))
                            .py(px(pad))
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
                        .when(!error.is_empty(), |empty| empty.description(error))
                        .fill(true),
                );
            }
            (None, None) => {
                column = column.child(empty_state("").loading(true).fill(true));
            }
        }
        let content = celleditor::dock(column.into_any_element(), &self.panel, &self.layout, cx);
        let frame = div().size_full().flex().flex_col().min_h_0().child(content);
        mark("proof-step", frame)
            .data("ready", self.ready.to_string())
            .data("step-key", self.key.clone())
    }
}

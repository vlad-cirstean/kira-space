//! One step of a proof: its description, its read-only query and its result.

use kira_core::view::query_state::{QueryState, QueryVariant, query_failed, query_state};
use kira_ui::ThumbsOf as _;
use kira_ui::controls::muted;
use kira_ui::controls::{MenuAt, Press};
use kira_ui::list::{ListHandle, ListRow, RowLook, list_row, roving};
use kira_ui::scale::{PROOF_QUERY_LINE, PROOF_QUERY_MAX_H};
use kira_ui::{Height, IconSize, Space, Width};
use kira_ui::{column, row};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use base64::Engine as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ObjectFit, ParentElement as _, Pixels, Point, Render, RenderImage, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Subscription, Window, div, img, point, px,
};
use kira_core::layout::LayoutStore;
use kira_core::timer::Debounce;
use kira_core::view::overlays::open_menu;
use kira_editor::{Editor, EditorLanguage, EditorOptions};
use kira_grid::{GridEvent, GridMarks, GridView, Selection};
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_markdown::{Fit, Flavour, Markdown, MarkdownEvent};
use kira_query::client;
use kira_query::client::CallError;
use kira_studio::page::TabularPage;
use kira_studio::pending::{Pending, RowIndex};
use kira_ui::controls::{badge, empty_state};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{mark, selectable, text};
use kira_wire::bridge::{PROOF_SERVICE_STEP, ProofStepArgs};
use kira_wire::proof::{StepDetail, ViewState};

use super::page;
use super::saved::{self, Saver, ViewStates};
use crate::celleditor::{self, CellPanel, PanelEvent, Selected};
use crate::doc_list::{self, Doc, DocList, ListState, copy_document_menu};
use crate::grid::source::{Meta, PageSource, column_order};
use crate::keyvalue::value_column;
use crate::result_grid;
use crate::view::{say, say_with};

type Entries = Rc<Vec<(String, String)>>;

/// What a document tab differs in from all open, documents by id and fields by row.
#[derive(Clone, Default)]
pub(super) struct DocsOpen {
    pub(super) closed: HashSet<String>,
    pub(super) folded: HashMap<usize, HashSet<String>>,
}

enum Body {
    Grid(Entity<GridView>, Rc<TabularPage>),
    Documents(Rc<Vec<Doc>>, ListState),
    Entries {
        entries: Entries,
        scroll: ScrollHandle,
        keys: ListHandle,
        selected: Option<usize>,
    },
    Markdown(Entity<Markdown>),
    Image(Picture),
    BadImage,
    Invalid(Message),
}

struct Picture {
    decoded: Arc<RenderImage>,
    format: &'static str,
    width: f32,
    height: f32,
    /// The step's description, which names the picture.
    description: SharedString,
}

pub(super) struct StepView {
    key: String,
    args: ProofStepArgs,
    step: Option<Result<Rc<StepDetail>, CallError>>,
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

pub(super) fn language(name: &str) -> EditorLanguage {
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

/// What a result that cannot be read says.
pub(super) const INVALID: Message = common::STATE_LOAD_FAILED_TITLE;

/// The query box: its lines up to a cap, with the editor's own 8 px paddings, as the web's.
pub(super) fn query_height(query: &str) -> f32 {
    let lines = query.lines().count().max(1) as f32;
    (lines * PROOF_QUERY_LINE + 2.0 * lengths::S_4).min(PROOF_QUERY_MAX_H)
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
        Self::read(args.clone(), cx);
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
            args,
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

    /// Writes a view still waiting to rest, and gives what a picture of this tab takes from it:
    /// the cell the dock shows and what its documents have closed.
    pub(super) fn settle(
        &mut self,
        cx: &mut Context<Self>,
    ) -> (Option<(Selected, SharedString)>, Option<DocsOpen>) {
        self.saver.write(cx);
        let words = self.panel.read(cx).format_words(cx);
        let docs = match &self.body {
            Some(Body::Documents(_, list)) => Some(DocsOpen {
                closed: list.toggled.clone(),
                folded: list.opened.clone(),
            }),
            _ => None,
        };
        (self.cell.clone().map(|cell| (cell, words)), docs)
    }

    fn read(args: ProofStepArgs, cx: &mut Context<Self>) {
        let call = client::call(PROOF_SERVICE_STEP, (args,), cx);
        cx.spawn(async move |this, cx| {
            let step = call.wait().await.map(Rc::new);
            this.update(cx, |this, cx| {
                this.step = Some(step);
                cx.notify();
            })
            .ok();
        })
        .detach();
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
                wrap: kira_editor::Wrap::On,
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
        let invalid = Body::Invalid(INVALID);
        let body = match step.view.as_str() {
            "markdown" => data["text"].as_str().map_or(invalid, |source| {
                self.markdown(source, &step.description, saved, window, cx)
            }),
            "image" => image(step, cx),
            "document" => page::documents(data).map_or(invalid, |page| {
                let docs = Rc::new(doc_list::docs_of(&page));
                let mut list = ListState::new(true);
                list.nested_open = true;
                list.selected = saved.selected_row.and_then(|row| usize::try_from(row).ok());
                if let Some(scroll) = list.list.kept_scroll() {
                    restore_offset(&scroll, saved);
                }
                Body::Documents(docs, list)
            }),
            "keyvalue" => page::entries(data).map_or(invalid, |entries| {
                let scroll = ScrollHandle::new();
                restore_offset(&scroll, saved);
                Body::Entries {
                    entries: Rc::new(entries),
                    scroll,
                    keys: ListHandle::new(),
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
                list.list.kept_scroll().as_ref().map(offset)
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
        (scroll, handle): (&ScrollHandle, &ListHandle),
        selected: Option<usize>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let listed: Vec<ListRow> = (0..entries.len())
            .map(|at| ListRow::new(at.to_string(), "console-result-kv-row"))
            .collect();
        let view = cx.entity();
        let pick = move |at: usize, _: &mut Window, cx: &mut gpui::App| {
            view.update(cx, |view, cx| view.select_entry(at, cx));
        };
        let keys = roving(listed, handle).on_move(pick.clone()).on_select(pick);
        let rows = entries.iter().enumerate().map(|(at, (field, value))| {
            let field = div().flex_none().grid_rule_right().child(
                muted(field.clone())
                    .wide(Width::W50)
                    .flex_none()
                    .pad_x(Space::S4),
            );
            let value = div()
                .flex_1()
                .min_w_0()
                .pad_x(Space::S4)
                .child(text(value.clone()));
            let stop = keys.stop(&at.to_string(), cx);
            let view = cx.entity();
            let press: Press = Rc::new(move |_, cx| {
                view.update(cx, |view, cx| view.select_entry(at, cx));
            });
            let view = cx.entity();
            let open: MenuAt = Rc::new(move |point, window, cx| {
                view.update(cx, |view, cx| view.entry_menu(at, point, window, cx));
            });
            list_row("console-result-kv-row", at.to_string())
                .focus_key(format!("proof-entry:{at}"))
                .focus_handle(&stop)
                .look(RowLook {
                    ground: (selected == Some(at)).then(|| colours::SELECT.hsla()),
                    gap: Some(Space::S0),
                    pad_y: Some(Space::S2),
                    ring: true,
                    rule: true,
                    rule_ink: Some(colours::GRID_LINE.hsla()),
                    option: true,
                    plain_cursor: true,
                    ..RowLook::default()
                })
                .inset(Space::S0)
                .selected(selected == Some(at))
                .row_menu(move |point, window, cx| open(point, window, cx))
                .on_press(move |window, cx| press(window, cx))
                .body(
                    kira_ui::row(Space::S0)
                        .items_stretch()
                        .child(mark("record-cell", field))
                        .child(mark("record-cell", value)),
                )
                .data("row", at.to_string())
        });
        div()
            .id("proof-entries")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .on_key_down({
                let keys = keys.clone();
                move |event, window, cx| keys.key_down(event, window, cx)
            })
            .children(rows)
            .thumbs_of(scroll)
            .into_any_element()
    }

    fn result(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match &self.body {
            None => div().into_any_element(),
            Some(Body::Grid(grid, _)) => result_grid::framed(grid).into_any_element(),
            Some(Body::Markdown(markdown)) => {
                div().size_full().child(markdown.clone()).into_any_element()
            }
            Some(Body::Entries {
                entries,
                scroll,
                selected,
                keys,
            }) => Self::entry_rows(entries, (scroll, keys), *selected, cx),
            Some(Body::Documents(docs, _)) if docs.is_empty() => {
                empty_state(say(studio::COMMON_NO_ROWS_EMPTY, cx))
                    .icon("table")
                    .fill(true)
                    .into_any_element()
            }
            Some(Body::Documents(docs, _)) => {
                let rows = (0..docs.len()).collect();
                doc_list::inset_list(self, rows, cx)
            }
            Some(Body::Image(picture)) => {
                let natural = picture.decoded.size(0);
                let drawn = img(gpui::ImageSource::Render(picture.decoded.clone()))
                    .size_full()
                    .object_fit(ObjectFit::ScaleDown);
                // The image element reports no accessible node, so its box does.
                let drawn = div()
                    .id("proof-picture")
                    .role(Role::Image)
                    .aria_label(picture.description.clone())
                    .w(px(picture.width))
                    .h(px(picture.height))
                    .max_w_full()
                    .max_h_full()
                    .child(drawn);
                let drawn = mark("proof-picture", drawn)
                    .data("format", picture.format)
                    .data("natural-width", i32::from(natural.width).to_string())
                    .data("natural-height", i32::from(natural.height).to_string());
                let region = say_with(
                    studio::PROOF_IMAGE_REGION_ARIA,
                    &[("description", Arg::from(picture.description.as_ref()))],
                    cx,
                );
                let centred = row(Space::S0)
                    .id("proof-image-region")
                    .role(Role::Region)
                    .aria_label(region)
                    .size_full()
                    .justify_center()
                    .overflow_hidden()
                    .child(drawn);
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
    Body::Image(Picture {
        decoded,
        format: format.mime_type(),
        width: size("width"),
        height: size("height"),
        description: step.description.clone().into(),
    })
}

impl DocList for StepView {
    const ROW: &'static str = "console-result-doc-row";
    const LINED: bool = true;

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
        let states = self.states.read(cx);
        let saved = states.step(self.saver.ordinal());
        let saved_failed = states.failed;
        let step = step.filter(|_| !saved_failed && failed.is_none() && saved.is_some());
        if self.body.is_none()
            && let (Some(step), Some(saved)) = (&step, &saved)
        {
            self.build(step, saved, window, cx);
        }
        self.keep(cx);
        let cell = self.cell.clone();
        self.panel
            .update(cx, |panel, cx| panel.show(cell, window, cx));
        let mut column = column(Space::S0).size_full().min_h_0();
        // The saved views' own failure has no words and no other try.
        let failed = if saved_failed {
            Some(QueryState::Failed {
                message: Default::default(),
                retry: None,
            })
        } else {
            failed.map(|error| {
                let view = cx.entity();
                query_failed(&error, move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.step = None;
                        Self::read(this.args.clone(), cx);
                        cx.notify();
                    });
                })
            })
        };
        match (&step, failed) {
            (Some(step), _) => {
                let source = badge("proof-step-source").child(text(step.source.clone()));
                let title = row(Space::S0)
                    .flex_1()
                    .min_w_0()
                    .min_h(Height::ControlLg.px())
                    .text_scale(TextSize::Lg)
                    .medium()
                    .child(mark(
                        "proof-step-description",
                        div().child(selectable(
                            "proof-description-text",
                            step.description.clone(),
                        )),
                    ));
                let line = || row(Space::S0).flex_none().tall(Height::ControlLg);
                let header = row(Space::S4)
                    .items_start()
                    .pad_x(Space::S5)
                    .pad_y(Space::S4)
                    .child(
                        line()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(kira_ui::icon(step_icon(&step.view)).sized(IconSize::Md)),
                    )
                    .child(title)
                    .child(line().child(source));
                column = column.child(mark("proof-step-header", header));
                if let Some(editor) = &self.editor {
                    let height = query_height(&step.query);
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
            (None, Some(failed)) => {
                self.ready = true;
                column = column.child(query_state(QueryVariant::Pane, failed, cx).element());
            }
            (None, None) => {
                let loading = query_state(QueryVariant::Pane, QueryState::Loading, cx);
                column = column.child(loading.element());
            }
        }
        let content = celleditor::dock(column.into_any_element(), &self.panel, &self.layout, cx);
        let frame = kira_ui::column(Space::S0)
            .size_full()
            .min_h_0()
            .child(content);
        mark("proof-step", frame)
            .data("ready", self.ready.to_string())
            .data("step-key", self.key.clone())
    }
}

//! The list of documents: a head line each, and the tree of the open ones. The documents view and
//! the console's document results host it.

use kira_ui::ScrollThumbs as _;
use kira_ui::column;
use kira_ui::controls::{MenuAt, RowMenu as _, pointer_press};
use kira_ui::controls::{clipped, inked};
use kira_ui::controls::{inked_of, muted, muted_sm_of};
use kira_ui::layout::{backed, body_box};
use kira_ui::scale::DOCUMENT_BODY_H;
use kira_ui::{IconSize, Space, Width};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, HighlightStyle, Pixels, Point, SharedString, Window, div, px,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_menu;
use kira_i18n::format;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::beautify;
use kira_studio::document::{self, Kind, Node, Token};
use kira_studio::page::DocumentPage;
use kira_studio::search::Scan;
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::icon::icon;
use kira_ui::list::{ListHandle, ListRow, RowLook, list_row, virtual_list};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours, lengths};
use kira_ui::tree::twisty_button;
use kira_ui::{mark, selectable, text};

use crate::view::{copy_item, counted, say, truncated_badge};

const HEAD: f32 = lengths::CONTROL_H_LG;
const LINE: f32 = lengths::CONTROL_H_SM;
/// The open tree's `pad_y`, above and below.
const BODY_PADDING: f32 = 2.0 * lengths::S_2;
/// A body that does not parse shows as text in a box of this height.
const RAW: f32 = DOCUMENT_BODY_H;
const INDENT: f32 = lengths::CONTROL_INLINE_H;
const TWISTY: f32 = lengths::CONTROL_INLINE_H;

/// One document of a shown page. Parsed once, when its row is first drawn.
pub(crate) struct Doc {
    /// Canonical EJSON.
    pub id: String,
    pub body: String,
    pub truncated: bool,
    pub id_label: SharedString,
    root: OnceCell<Option<Node>>,
    fields: OnceCell<Option<usize>>,
}

impl Doc {
    /// Missing when the body does not parse, as a cut one does not.
    pub(crate) fn root(&self) -> Option<&Node> {
        self.root
            .get_or_init(|| document::parse(&self.body))
            .as_ref()
    }

    /// The root's fields, without building the tree.
    fn field_count(&self) -> Option<usize> {
        *self
            .fields
            .get_or_init(|| document::field_count(&self.body))
    }
}

/// The documents of a page.
pub(crate) fn docs_of(page: &DocumentPage) -> Vec<Doc> {
    (0..page.row_count)
        .map(|row| {
            let id = page.ids.text(row).into_owned();
            Doc {
                id_label: document::id_label(&id).0.into(),
                body: page.bodies.text(row).into_owned(),
                truncated: page.bodies.is_truncated(row),
                id,
                root: OnceCell::new(),
                fields: OnceCell::new(),
            }
        })
        .collect()
}

/// What one list keeps between frames.
pub(crate) struct ListState {
    open_by_default: bool,
    /// Nested fields start open.
    pub nested_open: bool,
    /// The ids of the documents that differ from the default.
    pub toggled: HashSet<String>,
    /// Per row, the nested paths opened.
    pub opened: HashMap<usize, HashSet<String>>,
    /// A page row.
    pub selected: Option<usize>,
    /// The list's roving row and scroll position, by document id.
    pub list: ListHandle,
}

impl ListState {
    pub(crate) fn new(open_by_default: bool) -> Self {
        Self {
            open_by_default,
            nested_open: false,
            toggled: HashSet::new(),
            opened: HashMap::new(),
            selected: None,
            list: ListHandle::keeping_scroll(),
        }
    }

    pub(crate) fn is_open(&self, id: &str) -> bool {
        self.open_by_default != self.toggled.contains(id)
    }

    /// Scrolls to page row `row`.
    pub(crate) fn reveal(&self, docs: &[Doc], row: usize) {
        if let Some(doc) = docs.get(row) {
            self.list.reveal(doc.id.clone());
        }
    }

    /// Focuses the chosen row, or the first of the drawn `rows` with none chosen.
    pub(crate) fn focus_stop(&self, docs: &[Doc], rows: &[usize]) {
        let chosen = self.selected.filter(|row| rows.contains(row));
        let row = chosen.or_else(|| rows.first().copied());
        if let Some(doc) = row.and_then(|row| docs.get(row)) {
            self.list.focus(doc.id.clone());
        }
    }

    pub(crate) fn toggle(&mut self, id: &str) {
        if !self.toggled.remove(id) {
            self.toggled.insert(id.to_owned());
        }
    }

    pub(crate) fn set_all<'a>(&mut self, open: bool, ids: impl Iterator<Item = &'a str>) {
        self.toggled.clear();
        if open != self.open_by_default {
            self.toggled.extend(ids.map(str::to_owned));
        }
    }
}

/// A view that draws a document list.
pub(crate) trait DocList: Render + Sized {
    /// The test id of a row.
    const ROW: &'static str;
    /// Rows are ruled off with the grid line, as the proof window's results are.
    const LINED: bool = false;

    fn docs(&self) -> Option<Rc<Vec<Doc>>>;
    fn list_state(&self) -> Option<&ListState>;
    fn list_state_mut(&mut self) -> Option<&mut ListState>;

    /// The open set changed.
    fn open_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// What the menu of a document offers.
    fn row_menu_items(&self, body: &str, cx: &mut Context<Self>) -> Vec<MenuItem> {
        vec![copy_document_menu(body, cx)]
    }

    fn open_row_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let docs = self.docs();
        let Some(doc) = docs.as_ref().and_then(|docs| docs.get(row)) else {
            return;
        };
        if let Some(state) = self.list_state_mut() {
            state.selected = Some(row);
        }
        let items = self.row_menu_items(&doc.body, cx);
        open_menu(window, at, items, cx);
        cx.notify();
    }

    /// `Some` for a row the search matched; `true` for the match the bar stands on.
    fn search_match(&self, _row: usize) -> Option<bool> {
        None
    }

    /// The pattern a closed, matched row shows its preview line under.
    fn search_preview(&self) -> Option<Rc<RefCell<Scan>>> {
        None
    }

    /// What ends a head line.
    fn row_extras(&mut self, _row: usize, _cx: &mut Context<Self>) -> Vec<AnyElement> {
        Vec::new()
    }

    /// The row whose body is an editor, and how tall it is.
    fn editing(&self) -> Option<(usize, f32)> {
        None
    }

    fn row_editor(&mut self, _row: usize, _cx: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    fn toggle_document(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(state) = self.list_state_mut() {
            state.toggle(id);
        }
        self.open_changed(cx);
    }

    fn set_all_open(&mut self, open: bool, cx: &mut Context<Self>) {
        let docs = self.docs();
        let ids = docs.iter().flat_map(|d| d.iter()).map(|d| d.id.as_str());
        if let Some(state) = self.list_state_mut() {
            state.set_all(open, ids);
        }
        self.open_changed(cx);
    }

    fn toggle_path(&mut self, row: usize, path: &str, cx: &mut Context<Self>) {
        if let Some(state) = self.list_state_mut() {
            let paths = state.opened.entry(row).or_default();
            if !paths.remove(path) {
                paths.insert(path.to_owned());
            }
        }
        cx.notify();
    }
}

/// The formats one document copies as.
pub(crate) fn copy_document_menu(body: &str, cx: &App) -> MenuItem {
    let format = |id, label, said, to: fn(&str) -> String| {
        let body = body.to_owned();
        copy_item(id, label, said, move || to(&body), cx)
    };
    MenuItem::Submenu {
        entry: Entry::plain(
            "copy-document-submenu",
            say(studio::COPY_DOCUMENT_LABEL, cx),
        ),
        items: vec![
            format(
                "copy-plain-json",
                studio::COPY_PLAIN_JSON_LABEL,
                studio::COPY_PLAIN_JSON_ANNOUNCE,
                document::plain_json,
            ),
            format(
                "copy-document",
                studio::COPY_SHELL_MODE_LABEL,
                studio::COPY_SHELL_MODE_ANNOUNCE,
                document::shell_text,
            ),
            format(
                "copy-as-json",
                studio::COPY_CANONICAL_JSON_LABEL,
                studio::COPY_CANONICAL_JSON_ANNOUNCE,
                beautify::pretty_json,
            ),
            format(
                "copy-relaxed-json",
                studio::COPY_RELAXED_JSON_LABEL,
                studio::COPY_RELAXED_JSON_ANNOUNCE,
                document::relaxed_text,
            ),
        ],
    }
}

pub(crate) fn token_colour(token: Token) -> Colour {
    match token {
        Token::String => colours::SYNTAX_STRING,
        Token::Number => colours::SYNTAX_NUMBER,
        Token::Keyword => colours::SYNTAX_KEYWORD,
        Token::Bson => colours::SYNTAX_FUNCTION,
    }
}

/// What a closed object or array shows.
fn summary(node: &Node, cx: &App) -> String {
    summary_with(node, |noun, count| counted(noun, count, cx).to_string())
}

/// `summary` in the words of whoever draws it.
pub(crate) fn summary_with(node: &Node, counted: impl FnOnce(Message, i64) -> String) -> String {
    let count = node.children.len() as i64;
    let (empty, open, noun) = if node.kind == Kind::Object {
        ("{}", "{…}", studio::DOCUMENTS_ROW_FIELD_COUNT_STATUS)
    } else {
        ("[]", "[…]", studio::BROWSE_COUNT_STATUS)
    };
    if count == 0 {
        empty.to_owned()
    } else {
        format!("{open} {}", counted(noun, count))
    }
}

fn twisty(
    testid: &'static str,
    key: String,
    open: bool,
    cx: &App,
    toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (name, label) = if open {
        ("chevron-down", say(common::ACTION_COLLAPSE_LABEL, cx))
    } else {
        ("chevron-right", say(common::ACTION_EXPAND_LABEL, cx))
    };
    let glyph = icon(name).sized(IconSize::Sm).into_any_element();
    twisty_button(testid, key, label, glyph, toggle)
}

fn height<V: DocList>(view: &V, row: usize, doc: &Doc) -> f32 {
    if let Some((editing, height)) = view.editing()
        && editing == row
    {
        return HEAD + height;
    }
    let Some(state) = view.list_state().filter(|s| s.is_open(&doc.id)) else {
        let preview = view.search_preview().is_some() && view.search_match(row).is_some();
        return HEAD + if preview { LINE } else { 0.0 };
    };
    // With nothing nested open, a document draws one line per field.
    let opened = state.opened.get(&row);
    let lines = if opened.is_none() && !state.nested_open {
        doc.field_count()
    } else {
        let none = Default::default();
        let opened = opened.unwrap_or(&none);
        doc.root()
            .map(|root| document::lines(root, opened, state.nested_open).len())
    };
    lines.map_or(HEAD + RAW, |lines| {
        HEAD + lines as f32 * LINE + BODY_PADDING
    })
}

/// The list over `rows`, which are page rows in drawn order.
pub(crate) fn list<V: DocList>(view: &V, rows: Vec<usize>, cx: &mut Context<V>) -> AnyElement {
    listing(view, rows, false, cx)
}

/// The list as a result shows it: padded all round, with no scrollbar gutter.
pub(crate) fn inset_list<V: DocList>(
    view: &V,
    rows: Vec<usize>,
    cx: &mut Context<V>,
) -> AnyElement {
    listing(view, rows, true, cx)
}

fn listing<V: DocList>(view: &V, rows: Vec<usize>, inset: bool, cx: &mut Context<V>) -> AnyElement {
    let (Some(docs), Some(state)) = (view.docs(), view.list_state()) else {
        return div().into_any_element();
    };
    let count = rows.len();
    let mut listed = Vec::with_capacity(count);
    let mut sizes = Vec::with_capacity(count);
    for &row in &rows {
        let Some(doc) = docs.get(row) else { continue };
        listed.push(ListRow::new(doc.id.clone(), V::ROW));
        sizes.push(px(height(view, row, doc)));
    }
    let rows = Rc::new(rows);
    let entity = cx.entity();
    let select = |entity: Entity<V>, rows: Rc<Vec<usize>>, open: bool| {
        move |at: usize, _: &mut Window, cx: &mut App| {
            let Some(&row) = rows.get(at) else { return };
            entity.update(cx, |view: &mut V, cx| {
                if let Some(state) = view.list_state_mut() {
                    state.selected = Some(row);
                    cx.notify();
                }
                if open && let Some(id) = view.docs().and_then(|d| Some(d.get(row)?.id.clone())) {
                    view.toggle_document(&id, cx);
                }
            });
        }
    };
    let (on_select, on_open) = (
        select(entity.clone(), rows.clone(), false),
        select(entity.clone(), rows.clone(), true),
    );
    let (drawn, shown) = (rows.clone(), docs.clone());
    let list = virtual_list("virtual-list", listed, px(HEAD), move |ctx, _, cx| {
        let Some(&row) = drawn.get(ctx.index) else {
            return div().into_any_element();
        };
        entity.update(cx, |view: &mut V, cx| {
            draw_row(view, &shown, row, ctx.active, cx)
        })
    })
    .row_heights(sizes)
    .handle(&state.list)
    .own_press()
    .label(say(studio::COMMON_DOCUMENTS_ARIA, cx))
    .data("rowcount", count.to_string())
    .on_select(on_select)
    .on_open(on_open);
    // The web's list keeps its scrollbar's gutter.
    let list = if inset {
        list.padded(Space::S2)
    } else {
        list.gutter()
    };
    list.into_any_element()
}

fn draw_row<V: DocList>(
    view: &mut V,
    docs: &[Doc],
    row: usize,
    stop: bool,
    cx: &mut Context<V>,
) -> AnyElement {
    let editing = view.editing().is_some_and(|(at, _)| at == row);
    let extras = view.row_extras(row, cx);
    let matched = view.search_match(row);
    let (Some(doc), Some(state)) = (docs.get(row), view.list_state()) else {
        return div().into_any_element();
    };
    let open = state.is_open(&doc.id);
    let selected = state.selected == Some(row);
    let held = state.list.row_focus(&doc.id, stop, cx);
    let view_entity = cx.entity();
    let toggle = {
        let (view, id) = (view_entity.clone(), doc.id.clone());
        move |_: &mut Window, cx: &mut App| {
            view.update(cx, |view: &mut V, cx| view.toggle_document(&id, cx));
        }
    };
    let fields = doc.root().map_or(0, |r| r.children.len());
    let fields = counted(studio::DOCUMENTS_ROW_FIELD_COUNT_STATUS, fields as i64, cx);
    let current = matched == Some(true);
    let ground = match matched {
        Some(true) => Some(colours::SEARCH_MATCH_CURRENT.hsla()),
        Some(false) => Some(kira_ui::search_match()),
        None => open.then(|| colours::SELECT.hsla()),
    };
    let line = kira_ui::row(Space::S3)
        .w_full()
        .child(twisty(
            "document-toggle-expand",
            format!("document-twisty:{row}"),
            open,
            cx,
            toggle,
        ))
        .child(mark(
            "document-id",
            clipped(doc.id_label.clone())
                .flex_none()
                .max_wide(Width::W56)
                .font_data(),
        ))
        .child(badge("document-field-count").label(fields))
        .child(
            badge("document-byte-badge")
                .data_font(true)
                .label(format::bytes(doc.body.len() as f64)),
        )
        .children(doc.truncated.then(|| {
            let id = "document-truncated";
            truncated_badge(id, row, badge(id).variant(BadgeVariant::Warn), cx)
        }))
        .child(div().flex_1())
        .children(extras);
    let line = if current {
        inked_of(colours::BG, line).w_full().into_any_element()
    } else {
        line.into_any_element()
    };
    let choose = {
        let (view, held) = (view_entity.clone(), held.clone());
        move |window: &mut Window, cx: &mut App| {
            view.update(cx, |view: &mut V, cx| {
                if let Some(state) = view.list_state_mut() {
                    state.selected = Some(row);
                    held.focus(window, cx);
                    cx.notify();
                }
            });
        }
    };
    let head = list_row("document-head", doc.id_label.clone())
        .focus_handle(&held)
        .height_px(px(HEAD))
        .look(RowLook {
            ground,
            hover: (!open).then(|| colours::BG_INPUT.hsla()),
            edge: selected.then(|| colours::SELECT_EDGE.hsla()),
            option: true,
            ..RowLook::default()
        })
        .selected(selected)
        .data("nav-key", doc.id.clone())
        .data("tabindex", if stop { "0" } else { "-1" })
        .body(line);
    // The row's keys are the list's; the press here is the pointer's alone.
    let press_head = move |_, window: &mut Window, cx: &mut App| choose(window, cx);
    let head = pointer_press(div().id(("document-head-press", row)), press_head)
        .flex_none()
        .w_full()
        .child(head);
    let body = (open || editing).then(|| body(view, doc, row, cx));
    let preview = view
        .search_preview()
        .filter(|_| body.is_none() && matched.is_some())
        .map(|scan| preview(doc, &scan.borrow()));
    let open_menu: MenuAt = {
        let view = view_entity.clone();
        Rc::new(move |at, window, cx| {
            view.update(cx, |view: &mut V, cx| {
                view.open_row_menu(row, at, window, cx);
            });
        })
    };
    let element = column(Space::S0)
        .id(("document-row", row))
        .w_full()
        .h_full()
        .child(head)
        .children(body)
        .children(preview)
        .when(V::LINED, |el| el.grid_rule_bottom())
        // The row being edited keeps the focus in its editor.
        .when(!editing, |el| el.row_menu(&held, open_menu));
    mark(V::ROW, element)
        .data("id", SharedString::from(doc.id.clone()))
        .data("row", row.to_string())
        .into_any_element()
}

fn body<V: DocList>(view: &mut V, doc: &Doc, row: usize, cx: &mut Context<V>) -> AnyElement {
    let content = match (view.row_editor(row, cx), doc.root()) {
        (Some(editor), _) => editor,
        (None, Some(root)) => {
            let none = Default::default();
            let opened = view.list_state().and_then(|s| s.opened.get(&row));
            let opened = opened.unwrap_or(&none);
            let nested = view.list_state().is_some_and(|s| s.nested_open);
            let lines = document::lines(root, opened, nested);
            let lines: Vec<AnyElement> = lines
                .into_iter()
                .map(|line| tree_line(row, &line, cx))
                .collect();
            let tree = column(Space::S0)
                .id(("document-tree", row))
                .pad_y(Space::S2)
                .overflow_x_scroll()
                .children(lines);
            mark("document-tree", tree).into_any_element()
        }
        (None, None) => div()
            .id(("document-raw", row))
            .h(px(RAW))
            .pad_x(Space::S4)
            .overflow_scroll()
            .restrict_scroll_to_axis()
            .child(text(doc.body.clone()))
            .thumbs()
            .into_any_element(),
    };
    let body = backed(colours::BG_ELEVATED, content)
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .font_data()
        .text_scale(TextSize::Sm);
    mark("document-body", body).into_any_element()
}

fn tree_line<V: DocList>(row: usize, line: &document::Line, cx: &mut Context<V>) -> AnyElement {
    let node = line.node;
    let view = cx.entity();
    let chevron = if line.expandable {
        let path = node.path.clone();
        twisty(
            "document-tree-twisty",
            format!("tree-twisty:{row}:{path}"),
            line.expanded,
            cx,
            move |_, cx| view.update(cx, |view: &mut V, cx| view.toggle_path(row, &path, cx)),
        )
    } else {
        div().flex_none().w(px(TWISTY)).into_any_element()
    };
    let value = if node.kind == Kind::Scalar {
        mark(
            "document-tree-value",
            body_box().flex_none().child(inked_of(
                token_colour(node.token),
                selectable(
                    SharedString::from(format!("doc-value:{}", node.path)),
                    node.text.clone(),
                ),
            )),
        )
        .into_any_element()
    } else {
        mark(
            "document-tree-summary",
            muted(summary(node, cx)).flex_none(),
        )
        .into_any_element()
    };
    let element = kira_ui::row(Space::S1)
        .flex_none()
        .h(px(LINE))
        .pl(Space::S3.px() + px(INDENT * line.depth as f32))
        .pr(Space::S4.px())
        .whitespace_nowrap()
        .child(chevron)
        .children(
            (!node.key.is_empty())
                .then(|| inked(colours::SYNTAX_NAME, format!("{}:", node.key)).flex_none()),
        )
        .child(value);
    mark("document-tree-line", element)
        .font_data()
        .data("path", node.path.clone())
        .data("depth", line.depth.to_string())
        .into_any_element()
}

/// The one line a search reads, its matches marked.
fn preview(doc: &Doc, scan: &Scan) -> AnyElement {
    let line = document::preview_line(&doc.body);
    let style = HighlightStyle {
        background_color: Some(kira_ui::search_match()),
        ..HighlightStyle::default()
    };
    let found: Vec<_> = scan.ranges(&line).map(|range| (range, style)).collect();
    let element = muted_sm_of(text(line).highlights(found))
        .h(px(LINE))
        .pad_x(Space::S4)
        .truncate();
    mark("document-search-preview", element)
        .font_data()
        .into_any_element()
}

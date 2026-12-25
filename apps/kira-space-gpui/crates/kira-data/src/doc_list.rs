//! The list of documents: a head line each, and the tree of the open ones. The documents view and
//! the console's document results host it.

use gpui::relative;
use kira_ui::ScrollThumbs as _;
use kira_ui::ThumbsOf as _;
use kira_ui::controls::muted;
use kira_ui::scale::{BODY_LINE, DOCUMENT_BODY_H, HAIRLINE};
use kira_ui::{IconSize, Space, Width};
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Context, FocusHandle, HighlightStyle, KeyDownEvent, MouseButton,
    MouseDownEvent, Overflow, Pixels, Point, Role, ScrollStrategy, SharedString, Size, Window, div,
    px, size,
};
use gpui_component::{VirtualListScrollHandle, v_virtual_list};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::beautify;
use kira_studio::document::{self, Kind, Node, Token};
use kira_studio::page::DocumentPage;
use kira_studio::search::Scan;
use kira_ui::controls::{BadgeVariant, badge};
use kira_ui::icon::icon;
use kira_ui::list::{NavAction, NavRow, navigate};
use kira_ui::scroll::GUTTER;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{Colour, colours, lengths};
use kira_ui::tree::twisty_button;
use kira_ui::{mark, text};

use crate::view::{copy_item, counted, say, truncated_badge};

const HEAD: f32 = lengths::CONTROL_H_LG;
const LINE: f32 = lengths::CONTROL_H_SM;
const BODY_PADDING: f32 = 8.0;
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
}

impl Doc {
    /// Missing when the body does not parse, as a cut one does not.
    pub(crate) fn root(&self) -> Option<&Node> {
        self.root
            .get_or_init(|| document::parse(&self.body))
            .as_ref()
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
    pub scroll: VirtualListScrollHandle,
    pub focus: FocusHandle,
}

impl ListState {
    pub(crate) fn new(open_by_default: bool, cx: &mut App) -> Self {
        Self {
            open_by_default,
            nested_open: false,
            toggled: HashSet::new(),
            opened: HashMap::new(),
            selected: None,
            scroll: VirtualListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    pub(crate) fn is_open(&self, id: &str) -> bool {
        self.open_by_default != self.toggled.contains(id)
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

    fn docs(&self) -> Option<Rc<Vec<Doc>>>;
    fn list_state(&self) -> Option<&ListState>;
    fn list_state_mut(&mut self) -> Option<&mut ListState>;

    /// The open set changed.
    fn open_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    fn open_row_menu(
        &mut self,
        row: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );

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
        entry: Entry {
            id: "copy-document-submenu".into(),
            label: say(studio::COPY_DOCUMENT_LABEL, cx),
            ..Entry::default()
        },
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

fn token_colour(token: Token) -> Colour {
    match token {
        Token::String => colours::SYNTAX_STRING,
        Token::Number => colours::SYNTAX_NUMBER,
        Token::Keyword => colours::SYNTAX_KEYWORD,
        Token::Bson => colours::SYNTAX_FUNCTION,
    }
}

/// What a closed object or array shows.
fn summary(node: &Node, cx: &App) -> String {
    let count = node.children.len() as i64;
    let (empty, open, noun) = if node.kind == Kind::Object {
        ("{}", "{…}", studio::DOCUMENTS_ROW_FIELD_COUNT_STATUS)
    } else {
        ("[]", "[…]", studio::BROWSE_COUNT_STATUS)
    };
    if count == 0 {
        empty.to_owned()
    } else {
        format!("{open} {}", counted(noun, count, cx))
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
    let Some(root) = doc.root() else {
        return HEAD + RAW;
    };
    let none = Default::default();
    let opened = state.opened.get(&row).unwrap_or(&none);
    HEAD + document::lines(root, opened, state.nested_open).len() as f32 * LINE + BODY_PADDING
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
    let sizes: Rc<Vec<Size<Pixels>>> = Rc::new(
        rows.iter()
            .filter_map(|&row| Some(size(px(0.0), px(height(view, row, docs.get(row)?)))))
            .collect(),
    );
    let scroll = state.scroll.clone();
    let stop = state.selected.filter(|row| rows.contains(row));
    let stop = stop.or_else(|| rows.first().copied());
    let rows = Rc::new(rows);
    let (drawn, shown) = (rows.clone(), docs.clone());
    let mut list = v_virtual_list(
        cx.entity(),
        "document-rows",
        sizes,
        move |view: &mut V, range: Range<usize>, _, cx| {
            range
                .filter_map(|at| {
                    let row = *drawn.get(at)?;
                    Some(draw_row(view, &shown, row, stop == Some(row), cx))
                })
                .collect()
        },
    )
    .with_scroll_handle(&scroll)
    .track_scroll(&scroll);
    list.style().overflow.y = Some(Overflow::Scroll);
    let viewport = div()
        .id("document-listbox")
        .role(Role::ListBox)
        .aria_label(say(studio::COMMON_DOCUMENTS_ARIA, cx))
        .on_key_down(cx.listener(move |view: &mut V, event, window, cx| {
            list_key(view, &rows, event, window, cx);
        }))
        .size_full()
        // The web's list keeps its scrollbar's gutter.
        .map(|el| {
            if inset {
                el.pad(Space::S2)
            } else {
                el.pr(px(GUTTER))
            }
        })
        .child(list.thumbs_of(&*scroll));
    mark("virtual-list", viewport)
        .scroll(scroll.base_handle())
        .data("rowcount", count.to_string())
        .into_any_element()
}

fn list_key<V: DocList>(
    view: &mut V,
    rows: &[usize],
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let (Some(docs), Some(state)) = (view.docs(), view.list_state()) else {
        return;
    };
    let selected = state.selected.or_else(|| rows.first().copied());
    let key = event.keystroke.key.as_str();
    if key == "menu" || (key == "f10" && event.keystroke.modifiers.shift) {
        if let Some(row) = selected {
            let at = window.mouse_position();
            view.open_row_menu(row, at, window, cx);
        }
        return;
    }
    if (key == "enter" || key == "space")
        && let Some(row) = selected
        && let Some(doc) = docs.get(row)
    {
        if let Some(state) = view.list_state_mut() {
            state.selected = Some(row);
            cx.notify();
        }
        if key == "enter" {
            view.toggle_document(&doc.id, cx);
        }
        cx.stop_propagation();
        return;
    }
    let drawn: Vec<NavRow> = rows
        .iter()
        .map(|_| NavRow {
            disabled: false,
            depth: 0,
            has_children: false,
            expanded: false,
        })
        .collect();
    let at = selected.and_then(|row| rows.iter().position(|&r| r == row));
    if let NavAction::Move(to) = navigate(&drawn, at, key, false)
        && let Some(state) = view.list_state_mut()
    {
        state.selected = rows.get(to).copied();
        state.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }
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
    let view_entity = cx.entity();
    let toggle = {
        let (view, id) = (view_entity.clone(), doc.id.clone());
        move |_: &mut Window, cx: &mut App| {
            view.update(cx, |view: &mut V, cx| view.toggle_document(&id, cx));
        }
    };
    let fields = doc.root().map_or(0, |r| r.children.len());
    let fields = counted(studio::DOCUMENTS_ROW_FIELD_COUNT_STATUS, fields as i64, cx);
    let head = div()
        .id(("document-head", row))
        .aria_selected(selected)
        .aria_label(doc.id_label.clone())
        .when_some(stop.then(|| state.focus.clone()), |el, focus| {
            el.track_focus(&focus)
        })
        .flex()
        .flex_none()
        .items_center()
        .gap_by(Space::S3)
        .w_full()
        .h(px(HEAD))
        .pad_x(Space::S4)
        // The ring of the chosen head, its padding taken from the sides so words stay put.
        .when(selected, |el| {
            el.px(Space::S4.px() - px(HAIRLINE))
                .border(px(HAIRLINE))
                .border_color(colours::SELECT_EDGE.hsla())
        })
        .when(open, |el| el.bg(colours::SELECT.hsla()))
        .when(matched.is_some(), |el| el.bg(kira_ui::search_match()))
        .when(matched == Some(true), |el| {
            el.bg(colours::SEARCH_MATCH_CURRENT.hsla())
                .text_color(colours::BG.hsla())
        })
        .when(!open, |el| el.hover(|el| el.bg(colours::BG_INPUT.hsla())))
        .on_click(
            cx.listener(move |view: &mut V, _: &ClickEvent, window, cx| {
                if let Some(state) = view.list_state_mut() {
                    state.selected = Some(row);
                    state.focus.focus(window, cx);
                    cx.notify();
                }
            }),
        )
        .child(twisty(
            "document-toggle-expand",
            format!("document-twisty:{row}"),
            open,
            cx,
            toggle,
        ))
        .child(mark(
            "document-id",
            div()
                .flex_none()
                .max_wide(Width::W56)
                .truncate()
                .font_data()
                .child(text(doc.id_label.clone())),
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
    let head = mark("document-head", head)
        .data("nav-key", doc.id.clone())
        .data("tabindex", if stop { "0" } else { "-1" })
        .selected(selected)
        .role(Role::ListBoxOption, doc.id_label.clone());
    let head = match stop.then(|| state.focus.clone()) {
        Some(focus) => head.focus(&focus),
        None => head,
    };
    let body = (open || editing).then(|| body(view, doc, row, cx));
    let preview = view
        .search_preview()
        .filter(|_| body.is_none() && matched.is_some())
        .map(|scan| preview(doc, &scan.borrow()));
    let element = div()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |view: &mut V, event: &MouseDownEvent, window, cx| {
                view.open_row_menu(row, event.position, window, cx);
            }),
        )
        .child(head)
        .children(body)
        .children(preview);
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
            let tree = div()
                .id(("document-tree", row))
                .flex()
                .flex_col()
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
            .child(text(doc.body.clone()))
            .thumbs()
            .into_any_element(),
    };
    let body = div()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .bg(colours::BG_ELEVATED.hsla())
        .font_data()
        .text_scale(TextSize::Sm)
        .child(content);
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
            div()
                .flex_none()
                .line_height(relative(BODY_LINE))
                .text_color(token_colour(node.token).hsla())
                .child(text(node.text.clone())),
        )
        .into_any_element()
    } else {
        mark(
            "document-tree-summary",
            muted(summary(node, cx)).flex_none(),
        )
        .into_any_element()
    };
    let element = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_by(Space::S1)
        .h(px(LINE))
        .pl(Space::S3.px() + px(INDENT * line.depth as f32))
        .pr(Space::S4.px())
        .whitespace_nowrap()
        .child(chevron)
        .children((!node.key.is_empty()).then(|| {
            div()
                .flex_none()
                .text_color(colours::SYNTAX_NAME.hsla())
                .child(text(format!("{}:", node.key)))
        }))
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
    let element = div()
        .h(px(LINE))
        .pad_x(Space::S4)
        .truncate()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
        .child(text(line).highlights(found));
    mark("document-search-preview", element)
        .font_data()
        .into_any_element()
}

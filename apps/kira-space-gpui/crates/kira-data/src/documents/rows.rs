//! The list of documents: a head line each, and the tree of the open ones.

use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, KeyDownEvent, MouseButton, MouseDownEvent,
    Overflow, Role, ScrollStrategy, SharedString, Size, Window, div, px, size,
};
use gpui_component::{ActiveTheme as _, v_virtual_list};
use kira_i18n::format;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::document::{self, Kind, Node, Token};
use kira_ui::controls::{
    BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, empty_state,
};
use kira_ui::icon::icon;
use kira_ui::list::{NavAction, NavRow, navigate};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::{Colour, colours};
use kira_ui::{mark, text};

use crate::documents::edit::EDITOR_HEIGHT;
use crate::documents::{Doc, DocumentView, Shown};
use crate::view::{counted, say};

const HEAD: f32 = 26.0;
const LINE: f32 = 18.0;
const BODY_PADDING: f32 = 8.0;
/// A body that does not parse shows as text in a box of this height.
const RAW: f32 = 220.0;
const INDENT: f32 = 14.0;
const TWISTY: f32 = 14.0;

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
    mark(
        testid,
        div()
            .id(ElementId::Name(key.into()))
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(TWISTY))
            .text_color(colours::FG_MUTED.hsla())
            .on_click(move |_, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                toggle(window, cx);
            })
            .child(icon(name).size(13.0)),
    )
    .into_any_element()
}

impl DocumentView {
    fn height(&self, row: usize, doc: &Doc) -> f32 {
        if self.editing_row() == Some(row) {
            return HEAD + EDITOR_HEIGHT;
        }
        if !self.is_open(&doc.id) {
            return HEAD;
        }
        let Some(root) = &doc.root else {
            return HEAD + RAW;
        };
        let none = Default::default();
        let opened = self.opened.get(&row).unwrap_or(&none);
        HEAD + document::lines(root, opened, false).len() as f32 * LINE + BODY_PADDING
    }

    pub(super) fn list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let docs = self.shown.as_ref().map(|s| s.docs.len());
        let Some(count @ 1..) = docs else {
            let title = match docs {
                Some(_) => say(studio::DOCUMENTS_EMPTY, cx),
                None => say(common::STATE_LOADING_LOADING, cx),
            };
            let state = empty_state(title)
                .icon("json")
                .loading(docs.is_none())
                .fill(true);
            return mark("document-list", div().size_full().child(state)).into_any_element();
        };
        let shown: Rc<Shown> = self.shown.clone().unwrap_or_else(|| unreachable!());
        let sizes: Rc<Vec<Size<gpui::Pixels>>> = Rc::new(
            shown
                .docs
                .iter()
                .enumerate()
                .map(|(row, doc)| size(px(0.0), px(self.height(row, doc))))
                .collect(),
        );
        let mut list = v_virtual_list(
            cx.entity(),
            "document-rows",
            sizes,
            move |view, range: Range<usize>, _, cx| {
                range.map(|row| view.row(&shown, row, cx)).collect()
            },
        )
        .with_scroll_handle(&self.scroll)
        .track_scroll(&self.scroll);
        list.style().overflow.y = Some(Overflow::Scroll);
        let viewport = div()
            .id("document-listbox")
            .role(Role::ListBox)
            .aria_label(say(studio::COMMON_DOCUMENTS_ARIA, cx))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::list_key))
            .size_full()
            .child(list);
        let viewport = mark("virtual-list", viewport)
            .scroll(self.scroll.base_handle())
            .data("rowcount", count.to_string());
        mark("document-list", div().size_full().child(viewport)).into_any_element()
    }

    fn list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.clone() else {
            return;
        };
        let key = event.keystroke.key.as_str();
        if key == "menu" || (key == "f10" && event.keystroke.modifiers.shift) {
            if let Some(row) = self.selected {
                let at = window.mouse_position();
                self.open_row_menu(row, at, window, cx);
            }
            return;
        }
        if (key == "enter" || key == "space")
            && let Some(doc) = self.selected.and_then(|row| shown.docs.get(row))
        {
            if key == "enter" {
                self.toggle_document(&doc.id, cx);
            }
            cx.stop_propagation();
            return;
        }
        let rows: Vec<NavRow> = shown
            .docs
            .iter()
            .map(|_| NavRow {
                disabled: false,
                depth: 0,
                has_children: false,
                expanded: false,
            })
            .collect();
        if let NavAction::Move(to) = navigate(&rows, self.selected, key, false) {
            self.selected = Some(to);
            self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn row(&mut self, shown: &Shown, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(doc) = shown.docs.get(row) else {
            return div().into_any_element();
        };
        let open = self.is_open(&doc.id);
        let selected = self.selected == Some(row);
        let view = cx.entity();
        let toggle = {
            let (view, id) = (view.clone(), doc.id.clone());
            move |_: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| view.toggle_document(&id, cx));
            }
        };
        let fields = doc.root.as_ref().map_or(0, |r| r.children.len());
        let fields = counted(studio::DOCUMENTS_ROW_FIELD_COUNT_STATUS, fields as i64, cx);
        let head = div()
            .id(("document-head", row))
            .role(Role::ListBoxOption)
            .aria_selected(selected)
            .aria_label(doc.id_label.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .w_full()
            .h(px(HEAD))
            .px_2()
            .when(selected, |el| el.bg(colours::SELECT.hsla()))
            .hover(|el| el.bg(colours::BG_INPUT.hsla()))
            .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                view.selected = Some(row);
                view.focus.focus(window, cx);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    view.open_row_menu(row, event.position, window, cx);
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
                    .max_w(px(224.0))
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(text(doc.id_label.clone())),
            ))
            .child(badge("document-field-count").label(fields))
            .child(badge("document-byte-badge").label(format::bytes(doc.body.len() as f64)))
            .children(doc.truncated.then(|| {
                badge("document-truncated")
                    .label(say(studio::COMMON_TRUNCATED_STATUS, cx))
                    .variant(BadgeVariant::Warn)
            }))
            .child(div().flex_1())
            .children(self.editing_row().filter(|&at| at == row).map(|_| {
                badge("document-editing-badge")
                    .label(say(studio::DOCUMENTS_EDITING_STATUS, cx))
                    .variant(BadgeVariant::Warn)
            }))
            .children(self.row_actions(row, cx));
        let editing = self.editing_row() == Some(row);
        let body = (open || editing).then(|| self.body(doc, row, cx));
        let element = div()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .child(head)
            .children(body);
        mark("document-row", element)
            .data("id", SharedString::from(doc.id.clone()))
            .into_any_element()
    }

    fn body(&mut self, doc: &Doc, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let mono = cx.theme().mono_font_family.clone();
        let editing = self.editing_row() == Some(row);
        let content = match &doc.root {
            _ if editing => self.editor_panel(false, cx),
            Some(root) => {
                let none = Default::default();
                let opened = self.opened.get(&row).unwrap_or(&none);
                let lines = document::lines(root, opened, false);
                let lines: Vec<AnyElement> = lines
                    .into_iter()
                    .map(|line| tree_line(row, &line, cx))
                    .collect();
                let tree = div()
                    .id(("document-tree", row))
                    .flex()
                    .flex_col()
                    .py_1()
                    .overflow_x_scroll()
                    .children(lines);
                mark("document-tree", tree).into_any_element()
            }
            None => div()
                .id(("document-raw", row))
                .h(px(RAW))
                .px_2()
                .overflow_scroll()
                .child(text(doc.body.clone()))
                .into_any_element(),
        };
        let body = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(colours::BG_ELEVATED.hsla())
            .font_family(mono)
            .text_sm()
            .child(content);
        mark("document-body", body).into_any_element()
    }
}

impl DocumentView {
    /// Edit and delete, at the end of a head line.
    fn row_actions(&mut self, row: usize, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let gates = self.gates(cx);
        let edit_off = self.edit_off(&gates, row, cx);
        let view = cx.entity();
        let press = |f: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| f(view, row, window, cx));
            }
        };
        let button = |id: &'static str,
                      icon: &'static str,
                      off: Option<SharedString>,
                      label: SharedString| {
            action_button(id)
                .icon(icon)
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::default())
                .disabled(off.is_some())
                .tooltip(tooltip_card(off.unwrap_or(label)))
        };
        let edit = button(
            "document-edit",
            "edit",
            edit_off,
            say(common::ACTION_EDIT_LABEL, cx),
        )
        .on_press(press(Self::start_edit));
        let delete = button(
            "document-delete",
            "trash",
            gates.delete,
            say(common::ACTION_DELETE_LABEL, cx),
        )
        .on_press(press(Self::delete));
        [
            mark("document-edit-wrap", div().flex_none().child(edit)).into_any_element(),
            mark("document-delete-wrap", div().flex_none().child(delete)).into_any_element(),
        ]
    }
}

fn tree_line(row: usize, line: &document::Line, cx: &mut Context<DocumentView>) -> AnyElement {
    let node = line.node;
    let view = cx.entity();
    let chevron = if line.expandable {
        let path = node.path.clone();
        twisty(
            "document-tree-twisty",
            format!("tree-twisty:{row}:{path}"),
            line.expanded,
            cx,
            move |_, cx| view.update(cx, |view, cx| view.toggle_path(row, &path, cx)),
        )
    } else {
        div().flex_none().w(px(TWISTY)).into_any_element()
    };
    let value = if node.kind == Kind::Scalar {
        mark(
            "document-tree-value",
            div()
                .flex_none()
                .text_color(token_colour(node.token).hsla())
                .child(text(node.text.clone())),
        )
        .into_any_element()
    } else {
        mark(
            "document-tree-summary",
            div()
                .flex_none()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(summary(node, cx))),
        )
        .into_any_element()
    };
    let element = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .h(px(LINE))
        .pl(px(8.0 + INDENT * line.depth as f32))
        .pr_2()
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
        .data("path", node.path.clone())
        .data("depth", line.depth.to_string())
        .into_any_element()
}

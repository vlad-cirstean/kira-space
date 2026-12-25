//! The level's list: back and crumbs above the rows.

use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Pixels, Point, Role, Window, div, px};
use kira_core::shortcuts::{Shortcut, ShortcutId};
use kira_core::view::overlays::open_menu;
use kira_core::view::tree_panel::row_height;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::glossary::node_icon;
use kira_studio::path;
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, badge, empty_state};
use kira_ui::list::{ListRow, RowCtx, virtual_list};
use kira_ui::overlay::tooltip_card;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_ui::{icon, mark, text};

use super::BrowseView;
use crate::paged::RowStop;
use crate::view::{self, say, say_with};

/// The glyph of a redis key's type; `None` while it is unknown.
fn type_icon(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "string" => "symbol-string",
        "hash" => "symbol-object",
        "list" => "list-ordered",
        "set" => "symbol-enum",
        "zset" => "sort-precedence",
        "stream" => "pulse",
        _ => return None,
    })
}

impl BrowseView {
    fn crumbs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let segments: Vec<&str> = self.level.split('/').collect();
        let count = segments.len();
        let mut crumbs = Vec::new();
        for at in 0..count {
            let target = segments[..=at].join("/");
            let name = path::tail(&target).map_or_else(|| target.clone(), |(_, name)| name);
            if at > 0 {
                let slash = div().text_color(colours::FG_SUBTLE.hsla()).child(text("/"));
                crumbs.push(slash.into_any_element());
            }
            let view = cx.entity();
            let crumb = action_button("browse-crumb")
                .name(name.clone())
                .content(
                    div()
                        .px(px(lengths::S_1))
                        .when(at + 1 == count, |el| el.text_color(colours::FG.hsla()))
                        .child(text(name)),
                )
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Inline)
                .focus_key(format!("browse-crumb-{at}"))
                .on_press(move |window, cx| {
                    view.update(cx, |view, cx| {
                        // A crumb above the tab's container has nowhere to go.
                        if view.level != target && target.starts_with(&view.path) {
                            view.set_level(target.clone(), window, cx);
                        }
                    });
                });
            crumbs.push(crumb.into_any_element());
        }
        crumbs
    }

    fn list_head(&self, shown: usize, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let up = action_button("browse-up")
            .icon("arrow-left")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::KiraIcon)
            .disabled(self.level == self.path)
            .tooltip(tooltip_card(say(common::ACTION_BACK_LABEL, cx)))
            .on_press(move |window, cx| {
                view.update(cx, |view, cx| view.ascend(window, cx));
            });
        let total = self.nodes.len() as i64;
        let count = if self.filter.read(cx).value().trim().is_empty() {
            let args = [("count", Arg::from(total))];
            say_with(studio::BROWSE_COUNT_STATUS, &args, cx)
        } else {
            let args = [
                ("shown", Arg::from(shown as i64)),
                ("total", Arg::from(total)),
            ];
            say_with(studio::BROWSE_FILTERED_STATUS, &args, cx)
        };
        let head = view::toolbar_row()
            .child(up)
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(lengths::S_1))
                    .children(self.crumbs(cx)),
            )
            .child(
                div()
                    .ml_auto()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(mark("browse-count", div().child(text(count)))),
            );
        mark("browse-list-head", head).into_any_element()
    }

    fn row(&self, at: usize, stop: &RowStop) -> AnyElement {
        let Some(node) = self.nodes.get(at) else {
            return div().into_any_element();
        };
        let kind = self
            .key_types
            .get(&node.path)
            .filter(|_| node.kind == "key");
        let glyph = kind
            .and_then(|k| type_icon(k))
            .unwrap_or_else(|| node_icon(&node.kind));
        let selected = self.selected.as_ref() == Some(&node.path);
        let subtle = colours::FG_SUBTLE;
        let mut row = div()
            .id(("browse-row", at))
            .role(Role::ListBoxOption)
            .aria_label(node.name.clone())
            .aria_selected(selected)
            .track_focus(&stop.focus)
            .flex()
            .items_center()
            .gap_1()
            .size_full()
            .px_2()
            .when(selected, |el| el.bg(colours::SELECT.hsla()))
            .hover(|el| el.bg(colours::BG_INPUT.hsla()))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .size(px(16.0))
                    .items_center()
                    .justify_center()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(icon(glyph).size(13.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(node.name.clone())),
            );
        if let Some(kind) = kind.filter(|k| type_icon(k).is_some()) {
            row = row.child(badge("browse-key-type").label(kind.clone()).data_font(true));
        }
        if let Some(detail) = &node.detail {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(subtle)
                    .child(text(detail.clone())),
            );
        }
        stop.mark(mark("browse-row", row))
            .selected(selected)
            .data("path", node.path.clone())
            .data("kind", node.kind.clone())
            .into_any_element()
    }

    fn row_menu(
        &mut self,
        path: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A right click previews the row it opens the menu of.
        if self.node(path).is_some_and(|n| !n.has_children) {
            self.select(path.to_owned(), window, cx);
        }
        let items = self.menu(path, cx);
        if !items.is_empty() {
            open_menu(window, at, items, cx);
        }
    }

    /// Copy name and Delete from the keyboard run the focused row's menu entry.
    fn chord(&mut self, chord: &Shortcut, _: &mut Window, cx: &mut Context<Self>) {
        let ours = matches!(chord.id, ShortcutId::TreeCopyName | ShortcutId::TreeDelete);
        let active = self.list.active().filter(|_| ours);
        let Some(path) = active.map(|k| k.to_string()) else {
            cx.propagate();
            return;
        };
        let items = self.menu(&path, cx);
        if !kira_core::dialogs::context_menu::run_shortcut(&items, chord.id, cx) {
            cx.propagate();
        }
    }

    fn rows(&mut self, shown: Vec<usize>, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<ListRow> = shown
            .iter()
            .map(|&at| {
                let node = &self.nodes[at];
                ListRow::new(node.path.clone(), "browse-row")
            })
            .collect();
        let shown = Rc::new(shown);
        let view = cx.entity();
        let path_of = {
            let (view, shown) = (view.clone(), shown.clone());
            move |index: usize, cx: &App| {
                let at = *shown.get(index)?;
                Some(view.read(cx).nodes.get(at)?.path.clone())
            }
        };
        let path_of = Rc::new(path_of);
        let render = {
            let (view, shown, list) = (view.clone(), shown.clone(), self.list.clone());
            move |row: RowCtx, _: &mut Window, cx: &mut App| {
                let view = view.read(cx);
                let at = shown[row.index];
                let key = view.nodes.get(at).map_or("", |n| n.path.as_str());
                view.row(at, &RowStop::of(&list, key, row, cx))
            }
        };
        let act = |run: fn(&mut Self, String, &mut Window, &mut Context<Self>)| {
            let (view, path_of) = (view.clone(), path_of.clone());
            move |index: usize, window: &mut Window, cx: &mut App| {
                if let Some(path) = path_of(index, cx) {
                    view.update(cx, |view, cx| run(view, path, window, cx));
                }
            }
        };
        let menu = {
            let (view, path_of) = (view.clone(), path_of.clone());
            move |index: usize, at, window: &mut Window, cx: &mut App| {
                if let Some(path) = path_of(index, cx) {
                    view.update(cx, |view, cx| view.row_menu(&path, at, window, cx));
                }
            }
        };
        let visible = {
            let (view, shown) = (view.clone(), shown.clone());
            move |range: Range<usize>, _: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| {
                    let caps = kira_studio::Connections::shared(cx);
                    if !caps.read(cx).has_cap(&view.connection_id, "keyTypes") {
                        return;
                    }
                    let paths = shown
                        .get(range)
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|&at| view.nodes.get(at))
                        .filter(|n| n.kind == "key")
                        .map(|n| n.path.clone())
                        .collect();
                    view.visible(paths, cx);
                });
            }
        };
        virtual_list("browse-rows", rows, row_height(cx), render)
            .handle(&self.list)
            .on_select(act(Self::select))
            .on_open(act(Self::open))
            .on_menu(menu)
            .on_visible(visible)
            .into_any_element()
    }

    pub(super) fn list_pane(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown(cx);
        let count = shown.len();
        let loading = !self.loaded && self.loading.is_some();
        let empty = |title: gpui::SharedString, glyph: &'static str| {
            let panel = empty_state(title).icon(glyph).fill(true);
            mark("browse-empty", div().size_full().child(panel)).into_any_element()
        };
        let body = if loading {
            empty_state(say(common::STATE_LOADING_LOADING, cx))
                .loading(true)
                .fill(true)
                .into_any_element()
        } else if self.nodes.is_empty() {
            empty(say(studio::BROWSE_ITEMS_EMPTY, cx), "folder")
        } else if shown.is_empty() {
            empty(say(common::STATE_NO_MATCHES_EMPTY, cx), "search")
        } else {
            let rows = self.rows(shown, cx);
            mark("virtual-list", div().size_full().child(rows)).into_any_element()
        };
        div()
            .key_context("KiraTree")
            .on_action(cx.listener(Self::chord))
            .flex()
            .flex_col()
            .size_full()
            .child(self.list_head(count, cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}

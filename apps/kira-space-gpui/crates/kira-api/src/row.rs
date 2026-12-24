//! One row of the collections tree.

use gpui::{
    AnyElement, App, AppContext as _, Context, DragMoveEvent, Entity, HighlightStyle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::api::order::{RowKind, Zone};
use kira_studio::api::tree::Row;
use kira_ui::forms::InlineEdit;
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip;
use kira_ui::style::KiraStyle as _;
use kira_ui::style::faded;
use kira_ui::tokens::{colours, lengths};

use crate::panel::CollectionsPanel;

/// Row indent: depth 0 lines up with the panel header.
const INDENT: f32 = 14.0;
const INDENT_BASE: f32 = 6.0;
const METHOD_W: f32 = 56.0;

/// What a row drag carries; the panel holds the rest.
pub(crate) struct DraggedRows;

/// The count of a drag of several rows, under the pointer.
pub(crate) struct DragPreview {
    pub(crate) count: usize,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.count < 2 {
            return div().into_any_element();
        }
        let label = t(
            cx,
            studio::API_COLLECTIONS_DRAG_COUNT_ARIA,
            &[("count", self.count.into())],
        );
        mark(
            "collection-drag-count",
            div()
                .id("collection-drag-count")
                .role(Role::Status)
                .aria_label(label)
                .ml(px(12.0))
                .mt(px(12.0))
                .min_w(px(20.0))
                .px(px(lengths::S_2))
                .rounded_full()
                .bg(colours::FG.hsla())
                .text_color(colours::BG_CHROME.hsla())
                .text_center()
                .child(text(self.count.to_string())),
        )
        .into_any_element()
    }
}

/// What the tree's state adds to a row.
pub(crate) struct RowView<'a> {
    pub(crate) selected: bool,
    pub(crate) dragged: bool,
    /// Where a drop would land relative to this row.
    pub(crate) drop: Option<Zone>,
    pub(crate) query: &'a str,
    pub(crate) rename: Option<&'a Entity<InlineEdit>>,
}

fn twisty(row: &Row, panel: &WeakEntity<CollectionsPanel>, cx: &App) -> AnyElement {
    // A leaf keeps the column, so names stay aligned.
    if !row.has_children {
        return div().flex_none().size(px(14.0)).into_any_element();
    }
    let name = if row.expanded {
        common::ACTION_COLLAPSE_LABEL
    } else {
        common::ACTION_EXPAND_LABEL
    };
    let (panel, key) = (panel.clone(), row.key.clone());
    mark(
        "tree-twisty",
        div()
            .id(SharedString::from(format!("twisty:{key}")))
            .role(Role::Button)
            .aria_label(t(cx, name, &[]))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(14.0))
            .text_color(colours::FG_MUTED.hsla())
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                panel.update(cx, |panel, cx| panel.toggle(&key, cx)).ok();
            })
            .child(
                icon(if row.expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                })
                .size(13.0),
            ),
    )
    .into_any_element()
}

/// The name, its matched substrings marked.
fn name_text(name: &str, query: &str) -> impl IntoElement {
    let lower = name.to_lowercase();
    let style = HighlightStyle {
        background_color: Some(colours::SELECT.hsla()),
        ..HighlightStyle::default()
    };
    // Lower-casing may change byte lengths; then nothing is marked rather than the wrong bytes.
    let ranges: Vec<_> = if query.is_empty() || lower.len() != name.len() {
        Vec::new()
    } else {
        lower
            .match_indices(query)
            .map(|(at, hit)| at..at + hit.len())
            .filter(|r| name.is_char_boundary(r.start) && name.is_char_boundary(r.end))
            .map(|r| (r, style))
            .collect()
    };
    text(SharedString::from(name.to_owned()))
        .highlights(ranges)
        .mark_highlights("text-mark")
}

/// A collection is a library, a folder flips open, a request is named by its method.
fn lead(row: &Row, cx: &App) -> AnyElement {
    let chip = |testid: &'static str, label: String| {
        mark(
            testid,
            div()
                .flex_none()
                .w(px(METHOD_W))
                .text_center()
                .text_scale(kira_ui::style::TextSize::Sm)
                .truncate()
                .child(text(label)),
        )
        .into_any_element()
    };
    match row.kind {
        RowKind::Request if row.grpc => chip(
            "grpc-collection-chip",
            t(cx, studio::COMMON_GRPC_LABEL, &[]),
        ),
        RowKind::Request => chip("method-label", row.method.clone()),
        kind => {
            let glyph = match kind {
                RowKind::Collection => "folder-library",
                _ if row.expanded => "folder-opened",
                _ => "folder",
            };
            div()
                .flex_none()
                .text_color(colours::FG_MUTED.hsla())
                .child(icon(glyph).size(13.0))
                .into_any_element()
        }
    }
}

fn indicator(zone: Zone) -> AnyElement {
    let line = div()
        .absolute()
        .left_0()
        .right_0()
        .h(px(2.0))
        .bg(colours::FG.hsla());
    let (line, side) = if zone == Zone::Before {
        (line.top_0(), "before")
    } else {
        (line.bottom_0(), "after")
    };
    mark("tree-drop-indicator", line)
        .data("zone", side)
        .into_any_element()
}

pub(crate) fn render(
    row: &Row,
    view: &RowView<'_>,
    panel: &WeakEntity<CollectionsPanel>,
    cx: &App,
) -> AnyElement {
    let mut el = div()
        .id(SharedString::from(format!("row:{}", row.key)))
        .role(Role::TreeItem)
        .aria_level(row.depth + 1)
        .aria_selected(view.selected)
        .aria_label(SharedString::from(row.name.clone()))
        .relative()
        .flex()
        .items_center()
        .gap(px(lengths::S_1))
        .size_full()
        .pl(px(INDENT_BASE + INDENT * row.depth as f32))
        .pr(px(INDENT_BASE))
        .whitespace_nowrap()
        .overflow_hidden();
    if row.has_children {
        el = el.aria_expanded(row.expanded);
    }
    el = if view.drop == Some(Zone::Into) {
        el.bg(colours::BG_INPUT.hsla())
            .border_1()
            .border_color(colours::FG.hsla())
    } else if view.selected {
        el.bg(colours::SELECT.hsla())
    } else {
        el.hover(|el| el.bg(colours::BG_INPUT.hsla()))
    };
    if let Some(zone @ (Zone::Before | Zone::After)) = view.drop {
        el = el.child(indicator(zone));
    }
    el = el.child(twisty(row, panel, cx)).child(lead(row, cx));
    el = match view.rename {
        // A click in the field must not reach the row, which would take the focus and end the edit.
        Some(editor) => el.child(
            div()
                .id("rename")
                .flex_1()
                .min_w_0()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(editor.clone()),
        ),
        None => {
            let query = if row.matched { view.query } else { "" };
            let tip = if row.url.is_empty() {
                row.name.clone()
            } else {
                row.url.clone()
            };
            el.child(
                div()
                    .id("name")
                    .min_w_0()
                    .truncate()
                    .tooltip(tooltip(tip, None))
                    .child(name_text(&row.name, query)),
            )
        }
    };
    if view.rename.is_none() {
        let (start, key) = (panel.clone(), row.key.clone());
        el = el.on_drag(DraggedRows, move |_, _, _, cx| {
            let count = start
                .update(cx, |panel, cx| panel.begin_drag(&key, cx))
                .unwrap_or_default();
            cx.new(|_| DragPreview { count })
        });
    }
    let (over, key) = (panel.clone(), row.key.clone());
    let drop = panel.clone();
    el = el
        .on_drag_move(move |event: &DragMoveEvent<DraggedRows>, _, cx| {
            let (bounds, at) = (event.bounds, event.event.position);
            let fraction = f32::from(at.y - bounds.top()) / f32::from(bounds.size.height);
            over.update(cx, |panel, cx| {
                panel.drag_over(&key, bounds.contains(&at).then_some(fraction), cx);
            })
            .ok();
        })
        .on_drop(move |_: &DraggedRows, _, cx| {
            drop.update(cx, |panel, cx| panel.drop_rows(cx)).ok();
        });

    let alpha = if view.dragged { 0.5 } else { 1.0 };
    let mut marked = mark("collection-row", faded(el, alpha))
        .depth(row.depth)
        .data(
            "kind",
            match row.kind {
                RowKind::Collection => "collection",
                RowKind::Folder => "folder",
                RowKind::Request => "request",
            },
        )
        .data("id", row.id.clone())
        .data("key", row.key.clone());
    if let Some(zone) = view.drop {
        marked = marked.data(
            "drop-zone",
            match zone {
                Zone::Before => "before",
                Zone::Into => "into",
                Zone::After => "after",
            },
        );
    }
    marked.into_any_element()
}

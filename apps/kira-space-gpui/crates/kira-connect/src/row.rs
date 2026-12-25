//! One row of the project tree.

use gpui::{
    AnyElement, App, AppContext as _, Div, DragMoveEvent, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, div, px, relative,
};
use kira_core::text::t;
use kira_core::view::hue;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::tree::TreeRow;
use kira_ui::controls::{Tone, status_dot};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip;
use kira_ui::sr_only;
use kira_ui::tokens::{colours, lengths};
use kira_ui::tree::{RowShell, matched_text, row_shell};
use kira_ui::{KiraStyle as _, TextSize};

use crate::drag::{DraggedConnection, DropAt};
use crate::engines::by_kind;
use crate::panel::ProjectPanel;

/// What the connection a row sits under adds to it.
#[derive(Clone, Default)]
pub(crate) struct Under {
    /// The connection's stored colour name.
    pub(crate) colour: String,
    pub(crate) engine: String,
    pub(crate) status: String,
    /// The error of a failed connect, else the server version.
    pub(crate) status_detail: Option<String>,
    /// The connection's file has an error; the row keeps its last valid name and colour.
    pub(crate) unreadable: bool,
    /// The row can be picked up to reorder.
    pub(crate) draggable: bool,
    /// The drop line of a drag over this row: after it, else before.
    pub(crate) drop_after: Option<bool>,
}

fn node_icon(row: &TreeRow) -> &'static str {
    match row.kind.as_str() {
        "column" => {
            kira_studio::glossary::column_type_icon(row.detail.as_deref().unwrap_or_default())
        }
        "group" if row.expanded => "folder-opened",
        kind => kira_studio::glossary::node_icon(kind),
    }
}

/// The plural name of a kind. `function` holds procedures too on MariaDB and MySQL.
pub(crate) fn group_label(kind: &str, engine: &str, cx: &App) -> String {
    let message = match kind {
        "connection" => common::MODULE_CONNECTIONS_LABEL,
        "database" => studio::PROJECT_GROUP_DATABASE_LABEL,
        "schema" => studio::PROJECT_GROUP_SCHEMA_LABEL,
        "table" => studio::PROJECT_GROUP_TABLE_LABEL,
        "view" => studio::PROJECT_GROUP_VIEW_LABEL,
        "matview" => studio::PROJECT_GROUP_MATVIEW_LABEL,
        "sequence" => studio::PROJECT_GROUP_SEQUENCE_LABEL,
        "function" if matches!(engine, "mariadb" | "mysql") => studio::PROJECT_GROUP_ROUTINE_LABEL,
        "function" => studio::PROJECT_GROUP_FUNCTION_LABEL,
        "column" => studio::COMMON_COLUMNS_LABEL,
        "collection" => studio::API_COLLECTIONS_TITLE,
        "namespace" => studio::PROJECT_GROUP_NAMESPACE_LABEL,
        "key" => studio::BROWSE_LIST_ARIA,
        "topic" => studio::PROJECT_GROUP_TOPIC_LABEL,
        "partition" => studio::PROJECT_GROUP_PARTITION_LABEL,
        "consumerGroup" => studio::PROJECT_GROUP_CONSUMER_GROUP_LABEL,
        "queue" => studio::PROJECT_GROUP_QUEUE_LABEL,
        "bucket" => studio::PROJECT_GROUP_BUCKET_LABEL,
        "prefix" => studio::PROJECT_GROUP_PREFIX_LABEL,
        "object" => studio::PROJECT_FILTERS_DIALOG_OBJECTS_HEADING_LABEL,
        _ => return kind.to_owned(),
    };
    t(cx, message, &[])
}

fn status(under: &Under) -> AnyElement {
    let tone = match under.status.as_str() {
        "connected" => Tone::Ok,
        "connecting" => Tone::Warn,
        "error" => Tone::Error,
        _ => Tone::Muted,
    };
    let dot =
        status_dot(tone, under.status == "connecting", None).data("status", under.status.clone());
    let mut slot = div()
        .id("status")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .child(dot);
    if let Some(detail) = under.status_detail.clone() {
        slot = slot.tooltip(tooltip(detail, None));
    }
    slot.into_any_element()
}

/// The failure of a load or an action, clickable for its whole text.
fn error_chip(
    row: &TreeRow,
    message: &str,
    panel: &WeakEntity<ProjectPanel>,
    cx: &App,
) -> AnyElement {
    let (panel, key) = (panel.clone(), row.key.clone());
    let aria = t(
        cx,
        studio::PROJECT_ERROR_POPOVER_ARIA,
        &[("message", message.to_owned().into())],
    );
    mark(
        "error-popover-trigger",
        div()
            .id(SharedString::from(format!("error:{key}")))
            .role(Role::Button)
            .aria_label(aria)
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .ml_auto()
            .min_w_0()
            .text_color(colours::ERROR.hsla())
            .on_click(move |event, _, cx| {
                cx.stop_propagation();
                let at: Point<Pixels> = event.position();
                panel
                    .update(cx, |panel, cx| panel.show_error(&key, at, cx))
                    .ok();
            })
            .child(icon("error").size(13.0))
            .child(div().truncate().child(text(message.to_owned()))),
    )
    .into_any_element()
}

fn meta(value: &str) -> gpui::Div {
    div()
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
        .child(text(value.to_owned()))
}

/// Every row watches the drag, so a child row takes the line away; only a connection shows one.
fn drag_target(
    mut el: Stateful<Div>,
    row: &TreeRow,
    name: &str,
    draggable: bool,
    panel: &WeakEntity<ProjectPanel>,
) -> Stateful<Div> {
    let target = (row.kind == "connection").then(|| row.connection_id.clone());
    if draggable && let Some(id) = &target {
        let dragged = DraggedConnection {
            id: id.clone(),
            name: SharedString::from(name.to_owned()),
        };
        el = el.on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()));
    }
    let (watch, dropped) = (panel.clone(), panel.clone());
    el.on_drag_move(move |event: &DragMoveEvent<DraggedConnection>, _, cx| {
        let (bounds, at) = (event.bounds, event.event.position);
        if !bounds.contains(&at) {
            if let Some(id) = &target {
                watch.update(cx, |panel, cx| panel.leave(id, cx)).ok();
            }
            return;
        }
        let dragged = event.drag(cx).id.clone();
        let drop = target
            .clone()
            .filter(|id| *id != dragged)
            .map(|connection_id| DropAt {
                connection_id,
                after: at.y > bounds.center().y,
            });
        watch.update(cx, |panel, cx| panel.hover(drop, cx)).ok();
    })
    .on_drop(move |dragged: &DraggedConnection, _, cx| {
        let id = dragged.id.clone();
        dropped.update(cx, |panel, cx| panel.reorder(&id, cx)).ok();
    })
}

fn problem(cx: &App) -> impl IntoElement {
    let why = t(cx, common::CONFIG_FORM_UNREADABLE_STATUS, &[]);
    mark(
        "tree-connection-problem",
        div()
            .id("tree-connection-problem")
            .flex()
            .flex_none()
            .text_color(colours::ERROR.hsla())
            .tooltip(tooltip(why.clone(), None))
            .child(icon("error").size(13.0))
            .child(sr_only(why)),
    )
}

pub(crate) fn render(
    row: &TreeRow,
    under: &Under,
    query: &str,
    selected: bool,
    panel: &WeakEntity<ProjectPanel>,
    focus: Option<&FocusHandle>,
    cx: &App,
) -> AnyElement {
    let connection = row.kind == "connection";
    let name = match &row.group_kind {
        Some(kind) => group_label(kind, &under.engine, cx),
        None => row.name.clone(),
    };
    let band = hue::band(&under.colour);
    let shell = RowShell {
        key: row.key.clone().into(),
        label: name.clone().into(),
        depth: row.depth,
        has_children: row.has_children,
        expanded: row.expanded,
        loading: row.loading,
        selected,
        band,
    };
    let twisty = if row.expanded {
        common::ACTION_COLLAPSE_LABEL
    } else {
        common::ACTION_EXPAND_LABEL
    };
    let (weak, key) = (panel.clone(), row.key.clone());
    let mut el = row_shell(&shell, t(cx, twisty, &[]), move |window, cx| {
        weak.update(cx, |panel, cx| panel.toggle(&key, window, cx))
            .ok();
    });
    // The web tree row's `gap-1` and line height; the shared shell draws tighter.
    el = el.gap(px(lengths::S_2)).line_height(relative(1.5));
    if let Some(focus) = focus {
        el = el.track_focus(focus);
    }
    el = drag_target(el, row, &name, under.draggable, panel);
    if let Some(after) = under.drop_after {
        let line = div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(2.0))
            .bg(colours::ACCENT.hsla());
        let line = if after { line.bottom_0() } else { line.top_0() };
        el = el.child(mark("tree-drop-indicator", line));
    }
    if connection {
        el = el.child(status(under));
        if let Some(engine) = by_kind(&under.engine) {
            el = el.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(16.0))
                    .text_color(engine.accent.hsla())
                    .child(icon("database").size(13.0)),
            );
        }
    } else {
        el = el.child(
            div()
                .flex_none()
                .text_color(colours::FG_MUTED.hsla())
                .child(icon(node_icon(row)).size(13.0)),
        );
    }
    let query = if row.matched { query } else { "" };
    // The name keeps its width: what follows it gives way first.
    el = el.child(
        mark(
            "tree-label",
            div()
                .flex_none()
                .max_w_full()
                .truncate()
                .child(matched_text(&name, query).mark_highlights("text-mark")),
        )
        .data("slot", "highlighted-text"),
    );
    if connection && under.unreadable {
        el = el.child(problem(cx));
    }
    if !row.badges.is_empty() {
        el = el.child(
            div()
                .flex()
                .gap(px(lengths::S_1))
                .children(row.badges.iter().map(|badge| meta(badge))),
        );
    }
    // A connect failure has no row error: its reason shows here, truncated.
    let connect_error = (connection && under.status == "error")
        .then_some(under.status_detail.as_deref())
        .flatten();
    if let Some(message) = &row.error {
        el = el.child(error_chip(row, message, panel, cx));
    } else if let Some(message) = connect_error {
        el = el.child(mark(
            "connection-error-detail",
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_color(colours::ERROR.hsla())
                .child(text(message.to_owned())),
        ));
    } else if let Some(detail) = &row.detail {
        el = el.child(meta(detail).ml_auto().min_w_0().truncate());
    }
    // The pinned copy of a row has no focus of its own: the row itself holds it.
    let pinned = focus.is_none();
    let testid = if pinned {
        "tree-sticky-row"
    } else {
        "tree-row"
    };
    let mut marked = mark(testid, el)
        .data("path", row.path.clone())
        .data("kind", row.kind.clone())
        .data("hue", hue::resolved(&under.colour).to_owned());
    if let Some(focus) = focus {
        marked = marked.roving(focus);
    }
    if connection {
        marked = marked
            .data("connection-id", row.connection_id.clone())
            .data("status", under.status.clone());
    }
    if pinned {
        marked = marked.data("depth", row.depth.to_string());
    }
    marked.into_any_element()
}

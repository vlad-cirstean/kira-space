//! One row of the project tree.

use gpui::{
    AnyElement, App, AppContext as _, Div, DragMoveEvent, HighlightStyle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div, px,
};
use kira_core::text::t;
use kira_core::view::hue;
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::tree::TreeRow;
use kira_ui::controls::{SpinnerIcon, Tone, spinner, status_dot};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip;
use kira_ui::sr_only;
use kira_ui::tokens::{colours, lengths};

use crate::drag::{DraggedConnection, DropAt};
use crate::engines::by_kind;
use crate::panel::ProjectPanel;

/// Row indent: depth 0 lines up with the panel header.
const INDENT: f32 = 14.0;
const INDENT_BASE: f32 = 6.0;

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
        "database" => "database",
        "schema" | "namespace" => "symbol-namespace",
        "table" => "table",
        "view" => "eye",
        "matview" => "symbol-structure",
        "sequence" => "list-ordered",
        "function" => "symbol-method",
        "column" => column_type_icon(row.detail.as_deref().unwrap_or_default()),
        "collection" => "json",
        "key" => "tag",
        "topic" => "broadcast",
        "partition" => "symbol-array",
        "consumerGroup" => "organization",
        "queue" => "inbox",
        "bucket" => "archive",
        "object" => "file",
        "group" if row.expanded => "folder-opened",
        _ => "folder",
    }
}

/// `columnTypeIcon` of the web tree: the glyph of a column's declared type, in any of the engines'
/// spellings. A column with no type draws the string glyph.
fn column_type_icon(data_type: &str) -> &'static str {
    let lower = data_type.trim().to_lowercase();
    let mut name = lower.as_str();
    // ClickHouse wraps a type, sometimes twice; nullability says nothing about the value.
    while let Some(inner) = ["nullable(", "lowcardinality("]
        .iter()
        .find_map(|wrapper| name.strip_prefix(wrapper)?.strip_suffix(')'))
    {
        name = inner;
    }
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| name.starts_with(prefix));
    let word = name
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .next()
        .unwrap_or_default();
    if name.is_empty() {
        "symbol-string"
    } else if starts(&["tinyint(1)"]) {
        "symbol-boolean"
    // Before the numbers: `interval` starts with `int`.
    } else if starts(&["datetime", "timestamp", "time", "date", "year", "interval"]) {
        "calendar"
    } else if starts(&[
        "int",
        "uint",
        "numeric",
        "float",
        "double",
        "real",
        "decimal",
        "serial",
        "bigint",
        "smallint",
        "tinyint",
        "mediumint",
        "money",
    ]) {
        "symbol-numeric"
    } else if starts(&["bool"]) {
        "symbol-boolean"
    } else if starts(&["json"]) {
        "symbol-object"
    } else if name.contains("[]") || starts(&["array("]) {
        "symbol-array"
    } else if starts(&["uuid"]) {
        "symbol-key"
    } else if matches!(
        word,
        "bytea" | "blob" | "tinyblob" | "mediumblob" | "longblob" | "binary" | "varbinary" | "bit"
    ) {
        "file-binary"
    } else if starts(&[
        "char",
        "varchar",
        "character",
        "nchar",
        "nvarchar",
        "text",
        "ntext",
        "tinytext",
        "mediumtext",
        "longtext",
        "clob",
        "string",
        "citext",
        "fixedstring",
        "enum",
        "set",
    ]) {
        "symbol-string"
    } else {
        "symbol-misc"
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

/// The label's matched substrings, marked. `query` is lower-cased.
fn label(name: &str, query: &str) -> impl IntoElement {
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
    text(SharedString::from(name.to_owned())).highlights(ranges)
}

fn twisty(row: &TreeRow, panel: &WeakEntity<ProjectPanel>, cx: &App) -> AnyElement {
    // A leaf keeps the column, so names stay aligned.
    if !row.has_children {
        return div().flex_none().size(px(14.0)).into_any_element();
    }
    let (panel, key, expanded) = (panel.clone(), row.key.clone(), row.expanded);
    let glyph = if row.loading {
        mark(
            "tree-row-spinner",
            div().child(spinner(13.0, SpinnerIcon::Loading, None)),
        )
        .into_any_element()
    } else {
        icon(if expanded {
            "chevron-down"
        } else {
            "chevron-right"
        })
        .size(13.0)
        .into_any_element()
    };
    let name = if expanded {
        common::ACTION_COLLAPSE_LABEL
    } else {
        common::ACTION_EXPAND_LABEL
    };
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
            .on_click(move |_, window: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                panel
                    .update(cx, |panel, cx| panel.toggle(&key, window, cx))
                    .ok();
            })
            .child(glyph),
    )
    .into_any_element()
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
    cx: &App,
) -> AnyElement {
    let connection = row.kind == "connection";
    let name = match &row.group_kind {
        Some(kind) => group_label(kind, &under.engine, cx),
        None => row.name.clone(),
    };
    let band = hue::band(&under.colour);
    let mut el = div()
        .id(SharedString::from(format!("row:{}", row.key)))
        .role(Role::TreeItem)
        .aria_level(row.depth + 1)
        .aria_selected(selected)
        .aria_label(SharedString::from(name.clone()))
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
    el = match band {
        Some((_, hover)) if selected => el
            .bg(hover.hsla())
            .border_1()
            .border_color(colours::FG.hsla()),
        Some((rest, hover)) => el.bg(rest.hsla()).hover(move |el| el.bg(hover.hsla())),
        None if selected => el.bg(colours::SELECT.hsla()),
        None => el.hover(|el| el.bg(colours::BG_INPUT.hsla())),
    };
    el = drag_target(el, row, &name, under.draggable, panel);
    el = el.child(twisty(row, panel, cx));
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
                    .flex_none()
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
    el = el.child(mark(
        "tree-label",
        div()
            .flex_none()
            .max_w_full()
            .truncate()
            .child(label(&name, query)),
    ));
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
    let mut marked = mark("tree-row", el)
        .data("path", row.path.clone())
        .data("kind", row.kind.clone())
        .data(
            "hue",
            if band.is_some() {
                under.colour.clone()
            } else {
                String::new()
            },
        );
    if connection {
        marked = marked
            .data("connection-id", row.connection_id.clone())
            .data("status", under.status.clone());
    }
    marked.into_any_element()
}

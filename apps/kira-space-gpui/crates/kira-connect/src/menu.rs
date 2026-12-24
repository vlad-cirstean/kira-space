//! The context menus of the tree. A failure shows on the row it was asked from.

use std::rc::Rc;

use gpui::{AnyWindowHandle, App, ClipboardItem, Entity, SharedString, Task};
use kira_core::actions::Actions;
use kira_core::dialogs::confirm::{Choice, ConfirmDialog, Question, Tone};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::ShortcutId;
use kira_core::tabs::OpenTab;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_query::client::CallError;
use kira_studio::Connections;
use kira_studio::sql::{OpenSchema, SqlDialect};
use kira_studio::tree::{Tree, TreeRow, group_parent};
use kira_wire::bridge::{CONNECTIONS_SERVICE_REVEAL, ConnectionsRevealArgs};
use kira_wire::model::ConnectionSummary;

use crate::dialogs::Dialogs;
use crate::engines::{is_aws, is_file};
use crate::recent;
use crate::uri;

/// What a menu row acts through.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) tree: Entity<Tree>,
    pub(crate) connections: Entity<Connections>,
    pub(crate) dialogs: Entity<Dialogs>,
    pub(crate) tabs: Entity<TabsStore>,
    pub(crate) confirm: Option<Entity<ConfirmDialog>>,
}

/// The row a failure is shown on.
#[derive(Clone)]
struct At {
    ctx: Ctx,
    connection_id: String,
    path: String,
}

impl At {
    fn watch<T: 'static>(&self, task: Task<Result<T, CallError>>, cx: &mut App) {
        let (tree, id, path) = (
            self.ctx.tree.clone(),
            self.connection_id.clone(),
            self.path.clone(),
        );
        cx.spawn(async move |cx| {
            if let Err(error) = task.await {
                tree.update(cx, |tree, cx| tree.report(&id, &path, &error, cx));
            }
        })
        .detach();
    }

    fn fail(&self, message: String, cx: &mut App) {
        self.ctx.tree.update(cx, |tree, cx| {
            tree.report_message(&self.connection_id, &self.path, message, cx);
        });
    }
}

pub(crate) fn entry(id: &'static str, label: String, icon: &'static str) -> Entry {
    Entry {
        id: id.into(),
        test_id: None,
        label: label.into(),
        detail: None,
        icon: Some(SharedString::new_static(icon)),
        swatch: None,
        hint: None,
        disabled: false,
    }
}

fn item(
    entry: Entry,
    shortcut: Option<ShortcutId>,
    danger: bool,
    run: impl Fn(&mut App) + 'static,
) -> MenuItem {
    MenuItem::Item {
        entry,
        danger,
        shortcut,
        run: Rc::new(run),
    }
}

fn copy(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}

pub(crate) fn open(
    ctx: &Ctx,
    kind: &str,
    connection_id: &str,
    path: &str,
    reuse: bool,
    cx: &mut App,
) {
    // A tab of a deleted connection would fail every later save of the tabs.
    if ctx.connections.read(cx).record(connection_id).is_none() {
        return;
    }
    let tab = OpenTab {
        kind: kind.to_owned(),
        connection_id: Some(connection_id.to_owned()),
        path: path.to_owned(),
        state: kira_wire::Json::Null,
        workspace_id: None,
        reuse,
        preview: false,
        preview_cohort: false,
        replace: None,
    };
    recent::record(connection_id, path, kind, cx);
    ctx.tabs.update(cx, |tabs, cx| {
        tabs.open(tab, cx);
    });
}

/// The tab kind a row opens into on double click or Enter; `None` for a row that only expands.
pub(crate) fn tab_kind(ctx: &Ctx, row: &TreeRow, cx: &App) -> Option<&'static str> {
    Some(match row.kind.as_str() {
        "table" | "view" | "matview" => "data",
        "collection" => "document",
        "key" | "object" => "keyvalue",
        "topic" | "queue" => "stream",
        "database" | "bucket"
            if ctx
                .connections
                .read(cx)
                .has_cap(&row.connection_id, "keyBrowser") =>
        {
            "browse"
        }
        _ => return None,
    })
}

/// `schema.table` of a path, built here, never asked of the engine.
fn qualified_name(path: &str) -> String {
    const QUALIFIED: [&str; 7] = [
        "schema",
        "table",
        "view",
        "matview",
        "sequence",
        "function",
        "collection",
    ];
    path.split('/')
        .filter_map(kira_studio::path::tail)
        .filter(|(kind, _)| QUALIFIED.contains(kind))
        .map(|(_, name)| name)
        .collect::<Vec<_>>()
        .join(".")
}

fn copy_name(row: &TreeRow, qualified: bool, cx: &App) -> Vec<MenuItem> {
    let name = row.name.clone();
    let mut items = vec![item(
        entry(
            "copy-name",
            t(cx, common::ACTION_COPY_NAME_LABEL, &[]),
            "copy",
        ),
        Some(ShortcutId::TreeCopyName),
        false,
        move |cx| copy(name.clone(), cx),
    )];
    if qualified {
        let path = row.path.clone();
        items.push(item(
            entry(
                "copy-qualified-name",
                t(cx, studio::PROJECT_MENU_COPY_QUALIFIED_NAME_LABEL, &[]),
                "copy",
            ),
            None,
            false,
            move |cx| copy(qualified_name(&path), cx),
        ));
    }
    items
}

/// Open and Open in new tab.
fn open_items(
    ctx: &Ctx,
    row: &TreeRow,
    kind: &'static str,
    (id, new_id): (&'static str, &'static str),
    label: String,
    icon: &'static str,
    cx: &App,
) -> Vec<MenuItem> {
    let make = |id: &'static str, label: String, reuse: bool, shortcut| {
        let (ctx, connection_id, path) = (ctx.clone(), row.connection_id.clone(), row.path.clone());
        item(entry(id, label, icon), shortcut, false, move |cx| {
            open(&ctx, kind, &connection_id, &path, reuse, cx);
        })
    };
    vec![
        make(id, label, true, Some(ShortcutId::TreeOpen)),
        make(
            new_id,
            t(cx, common::ACTION_OPEN_IN_NEW_TAB_LABEL, &[]),
            false,
            None,
        ),
    ]
}

fn definition(ctx: &Ctx, row: &TreeRow, cx: &App) -> Option<MenuItem> {
    ctx.connections
        .read(cx)
        .has_cap(&row.connection_id, "definition")
        .then(|| {
            let (ctx, id, path) = (ctx.clone(), row.connection_id.clone(), row.path.clone());
            item(
                entry(
                    "open-definition",
                    t(cx, studio::PROJECT_MENU_OPEN_DEFINITION_LABEL, &[]),
                    "file-code",
                ),
                None,
                false,
                move |cx| open(&ctx, "definition", &id, &path, true, cx),
            )
        })
}

fn console(ctx: &Ctx, row: &TreeRow, cx: &App) -> Option<MenuItem> {
    ctx.connections
        .read(cx)
        .has_cap(&row.connection_id, "sql")
        .then(|| {
            let (ctx, id, path) = (ctx.clone(), row.connection_id.clone(), row.path.clone());
            item(
                entry(
                    "open-console",
                    t(cx, studio::PROJECT_MENU_OPEN_CONSOLE_LABEL, &[]),
                    "terminal",
                ),
                None,
                false,
                move |cx| open(&ctx, "console", &id, &path, false, cx),
            )
        })
}

fn refresh_item(cx: &App, run: impl Fn(&mut App) + 'static) -> MenuItem {
    item(
        entry(
            "refresh",
            t(cx, common::ACTION_REFRESH_LABEL, &[]),
            "refresh",
        ),
        None,
        false,
        run,
    )
}

pub(crate) fn collapse_all(tree: &Entity<Tree>, cx: &App) -> MenuItem {
    let tree = tree.clone();
    item(
        entry(
            "collapse-all",
            t(cx, common::ACTION_COLLAPSE_ALL_LABEL, &[]),
            "collapse-all",
        ),
        None,
        false,
        move |cx| tree.update(cx, |tree, cx| tree.collapse_all(cx)),
    )
}

/// The URI of a URI-mode connection is stored sealed, so copying it is a gated reveal.
fn reveal_uri(at: At, name: String, confirmed: bool, cx: &mut App) {
    let call = client::call(
        CONNECTIONS_SERVICE_REVEAL,
        (ConnectionsRevealArgs {
            id: at.connection_id.clone(),
            confirmed,
        },),
        cx,
    );
    cx.spawn(async move |cx| {
        let result = call.wait().await;
        cx.update(|cx| match result {
            Err(error) => at.fail(kira_query::error::error_text(&error), cx),
            Ok(answer) => match answer.outcome.as_str() {
                "revealed" => match answer.uri {
                    Some(uri) => copy(uri, cx),
                    None => at.fail(t(cx, studio::PROJECT_MENU_NO_STORED_URI_ERROR, &[]), cx),
                },
                "cancelled" => {}
                "confirmation-required" if !confirmed => confirm_reveal(at, name, cx),
                _ => {
                    let message = answer
                        .error
                        .unwrap_or_else(|| t(cx, studio::PROJECT_URI_REVEAL_FAILED_ERROR, &[]));
                    at.fail(message, cx);
                }
            },
        });
    })
    .detach();
}

/// Asks in the window's confirm dialog and acts on a yes.
fn ask(
    at: At,
    title: String,
    message: String,
    confirm_label: String,
    tone: Tone,
    yes: impl FnOnce(At, &mut App) + 'static,
    cx: &mut App,
) {
    let Some(dialog) = at.ctx.confirm.clone() else {
        return;
    };
    let question = Question {
        title,
        message,
        confirm_label,
        tone,
        secondary_label: String::new(),
        run: None,
    };
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice == Choice::Confirm {
                    yes(at, cx);
                }
            },
            cx,
        );
    });
}

fn confirm_reveal(at: At, name: String, cx: &mut App) {
    let title = t(cx, studio::PROJECT_URI_REVEAL_CONFIRM_TITLE, &[]);
    let message = t(
        cx,
        studio::PROJECT_URI_REVEAL_CONFIRM_BODY,
        &[("name", name.clone().into())],
    );
    let label = t(cx, common::ACTION_REVEAL_LABEL, &[]);
    let reveal = move |at, cx: &mut App| reveal_uri(at, name, true, cx);
    ask(at, title, message, label, Tone::Primary, reveal, cx);
}

fn confirm_delete(at: At, name: &str, cx: &mut App) {
    let body = t(
        cx,
        studio::PROJECT_DELETE_CONNECTION_CONFIRM_BODY,
        &[("name", name.to_owned().into())],
    );
    let title = t(cx, studio::PROJECT_DELETE_CONNECTION_CONFIRM_TITLE, &[]);
    let message = format!("{body} {}", t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]));
    let label = t(cx, common::ACTION_DELETE_LABEL, &[]);
    let delete = |at: At, cx: &mut App| {
        let id = at.connection_id.clone();
        let task = at.ctx.connections.update(cx, |c, cx| c.delete(&id, cx));
        at.watch(task, cx);
    };
    ask(at, title, message, label, Tone::Danger, delete, cx);
}

/// Opens on the row's own path, so the dialog starts expanded there.
fn filters(at: &At, cx: &App) -> MenuItem {
    let (dialogs, id, path) = (
        at.ctx.dialogs.clone(),
        at.connection_id.clone(),
        at.path.clone(),
    );
    item(
        entry(
            "filters",
            t(cx, studio::PROJECT_MENU_FILTERS_LABEL, &[]),
            "filter",
        ),
        None,
        false,
        move |cx| dialogs.update(cx, |d, cx| d.open_filters(&id, &path, cx)),
    )
}

fn schema(connection_id: String, window: AnyWindowHandle, cx: &App) -> MenuItem {
    item(
        entry(
            "schema",
            t(cx, studio::PROJECT_MENU_EDIT_SCHEMA_LABEL, &[]),
            "symbol-structure",
        ),
        None,
        false,
        move |cx| {
            let connection_id = connection_id.clone();
            Actions::run(OpenSchema { connection_id }, window, cx);
        },
    )
}

fn connection_menu(at: &At, row: &TreeRow, window: AnyWindowHandle, cx: &App) -> Vec<MenuItem> {
    let ctx = &at.ctx;
    let status = ctx.connections.read(cx).status(&row.connection_id);
    let live = matches!(status, "connected" | "connecting");
    let record: Option<ConnectionSummary> =
        ctx.connections.read(cx).record(&row.connection_id).cloned();

    let (id, label, icon) = if live {
        (
            "disconnect",
            t(cx, studio::PROJECT_MENU_DISCONNECT_LABEL, &[]),
            "debug-disconnect",
        )
    } else {
        ("connect", t(cx, common::ACTION_CONNECT_LABEL, &[]), "plug")
    };
    let lifecycle = at.clone();
    let mut items = vec![item(entry(id, label, icon), None, false, move |cx| {
        let id = lifecycle.connection_id.clone();
        let task = lifecycle.ctx.connections.update(cx, |c, cx| {
            if live {
                c.disconnect(&id, cx)
            } else {
                c.connect(&id, cx)
            }
        });
        lifecycle.watch(task, cx);
    })];

    let refreshed = at.clone();
    items.push(refresh_item(cx, move |cx| {
        let id = refreshed.connection_id.clone();
        refreshed
            .ctx
            .tree
            .update(cx, |tree, cx| tree.refresh_connection(&id, cx));
    }));

    let file = record.as_ref().map(|r| r.file.clone()).unwrap_or_default();
    let mut edit = entry(
        "edit",
        t(cx, studio::PROJECT_MENU_EDIT_FILE_LABEL, &[]),
        "edit",
    );
    edit.disabled = file.is_empty();
    let dialogs = ctx.dialogs.clone();
    items.push(item(edit, None, false, move |cx| {
        dialogs.update(cx, |d, cx| d.open_file(&file, cx));
    }));

    // Only a network kind in fields mode has a user and password of its own.
    let takes_credentials = record
        .as_ref()
        .is_some_and(|r| r.mode == "fields" && !is_file(&r.kind) && !is_aws(&r.kind));
    if takes_credentials {
        let (dialogs, id) = (ctx.dialogs.clone(), row.connection_id.clone());
        items.push(item(
            entry(
                "update-credentials",
                t(cx, studio::PROJECT_MENU_UPDATE_CREDENTIALS_LABEL, &[]),
                "key",
            ),
            None,
            false,
            move |cx| dialogs.update(cx, |d, cx| d.open_credentials(&id, cx)),
        ));
    }

    let duplicated = at.clone();
    items.push(item(
        entry(
            "duplicate",
            t(cx, common::ACTION_DUPLICATE_LABEL, &[]),
            "files",
        ),
        Some(ShortcutId::TreeDuplicate),
        false,
        move |cx| {
            let id = duplicated.connection_id.clone();
            let task = duplicated
                .ctx
                .connections
                .update(cx, |c, cx| c.duplicate(&id, cx));
            duplicated.watch(task, cx);
        },
    ));
    items.extend(copy_name(row, false, cx));

    let sql = record
        .as_ref()
        .is_some_and(|r| SqlDialect::of_kind(&r.kind).is_some());
    let copied = at.clone();
    items.push(item(
        entry(
            "copy-uri",
            t(cx, studio::PROJECT_MENU_COPY_URI_LABEL, &[]),
            "link",
        ),
        Some(ShortcutId::TreeCopyUri),
        false,
        move |cx| {
            let Some(record) = &record else { return };
            if record.mode == "uri" {
                reveal_uri(copied.clone(), record.name.clone(), false, cx);
            } else {
                copy(uri::format(record), cx);
            }
        },
    ));
    items.push(filters(at, cx));
    if sql {
        items.push(schema(row.connection_id.clone(), window, cx));
    }
    items.extend(console(ctx, row, cx));
    items.push(MenuItem::Separator);
    let deleted = at.clone();
    let name = row.name.clone();
    items.push(item(
        entry("delete", t(cx, common::ACTION_DELETE_LABEL, &[]), "trash"),
        Some(ShortcutId::TreeDelete),
        true,
        move |cx| confirm_delete(deleted.clone(), &name, cx),
    ));
    items
}

pub(crate) fn for_row(
    ctx: &Ctx,
    row: &TreeRow,
    window: AnyWindowHandle,
    cx: &App,
) -> Vec<MenuItem> {
    let path = if row.kind == "group" {
        group_parent(&row.path)
    } else {
        &row.path
    };
    let at = At {
        ctx: ctx.clone(),
        connection_id: row.connection_id.clone(),
        path: path.to_owned(),
    };
    let object_refresh = |cx: &App| {
        let (tree, id, path) = (
            ctx.tree.clone(),
            row.connection_id.clone(),
            row.path.clone(),
        );
        refresh_item(cx, move |cx| {
            tree.update(cx, |tree, cx| tree.refresh_object(&id, &path, cx));
        })
    };
    let listing_refresh = |cx: &App| {
        let (tree, id, path) = (ctx.tree.clone(), row.connection_id.clone(), path.to_owned());
        refresh_item(cx, move |cx| {
            tree.update(cx, |tree, cx| tree.refresh(&id, &path, cx));
        })
    };
    match row.kind.as_str() {
        "group" => vec![listing_refresh(cx), collapse_all(&ctx.tree, cx)],
        "connection" => connection_menu(&at, row, window, cx),
        "database" | "schema" | "bucket" => {
            let mut items = Vec::new();
            if tab_kind(ctx, row, cx) == Some("browse") {
                let (ctx, id, path) = (ctx.clone(), row.connection_id.clone(), row.path.clone());
                let label = if row.kind == "bucket" {
                    studio::PROJECT_MENU_BROWSE_OBJECTS_LABEL
                } else {
                    studio::PROJECT_MENU_BROWSE_KEYS_LABEL
                };
                items.push(item(
                    entry("browse", t(cx, label, &[]), "list-tree"),
                    Some(ShortcutId::TreeOpen),
                    false,
                    move |cx| open(&ctx, "browse", &id, &path, true, cx),
                ));
            }
            items.push(listing_refresh(cx));
            items.extend(copy_name(row, false, cx));
            items.push(filters(&at, cx));
            items.extend(console(ctx, row, cx));
            items
        }
        "table" | "view" | "matview" | "collection" => {
            let (tab, ids, label, icon) = if row.kind == "collection" {
                (
                    "document",
                    ("open-document", "open-document-new-tab"),
                    common::ACTION_OPEN_LABEL,
                    "json",
                )
            } else {
                (
                    "data",
                    ("open-data", "open-data-new-tab"),
                    studio::PROJECT_MENU_OPEN_DATA_LABEL,
                    "table",
                )
            };
            let label = t(cx, label, &[]);
            let mut items = open_items(ctx, row, tab, ids, label, icon, cx);
            items.extend(definition(ctx, row, cx));
            items.extend(console(ctx, row, cx));
            items.push(object_refresh(cx));
            items.extend(copy_name(row, true, cx));
            items
        }
        "topic" | "queue" => {
            let mut items = open_items(
                ctx,
                row,
                "stream",
                ("open-stream", "open-stream-new-tab"),
                t(cx, common::ACTION_OPEN_LABEL, &[]),
                "broadcast",
                cx,
            );
            items.extend(definition(ctx, row, cx));
            items.extend(copy_name(row, false, cx));
            items
        }
        "consumerGroup" => {
            let mut items: Vec<MenuItem> = definition(ctx, row, cx).into_iter().collect();
            items.extend(copy_name(row, true, cx));
            items
        }
        "sequence" | "function" => copy_name(row, true, cx),
        _ => Vec::new(),
    }
}

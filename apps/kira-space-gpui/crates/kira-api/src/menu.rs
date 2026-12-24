//! The context menus of the collections tree and the delete question.

use std::rc::Rc;

use gpui::{AnyWindowHandle, App, ClipboardItem, Entity, WeakEntity};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::announce::announce;
use kira_core::dialogs::confirm::{Choice, ConfirmDialog, Question, Tone};
use kira_core::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use kira_core::shortcuts::ShortcutId;
use kira_core::text::t;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, shared, studio, workbench};
use kira_studio::api::order::{Picked, RowKind};
use kira_studio::api::tree::Row;
use kira_wire::bridge::CollectionSummary;

use crate::panel::CollectionsPanel;
use crate::tabs;

/// What a menu row acts through.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) panel: WeakEntity<CollectionsPanel>,
    pub(crate) window: AnyWindowHandle,
}

impl Ctx {
    fn item(
        &self,
        id: &str,
        label: String,
        icon: &'static str,
        shortcut: Option<ShortcutId>,
        danger: bool,
        run: impl Fn(&mut CollectionsPanel, &mut gpui::Context<CollectionsPanel>) + 'static,
    ) -> MenuItem {
        let panel = self.panel.clone();
        MenuItem::Item {
            entry: entry(id, label, icon),
            danger,
            shortcut,
            run: Rc::new(move |cx: &mut App| {
                panel.update(cx, |panel, cx| run(panel, cx)).ok();
            }),
        }
    }

    fn environments(&self, collection_id: Option<String>, id: &str, cx: &App) -> MenuItem {
        let window = self.window;
        MenuItem::Item {
            entry: entry(
                id,
                t(cx, common::MODULE_VARIABLES_LABEL, &[]),
                "variable-group",
            ),
            danger: false,
            shortcut: (id == "environments").then_some(ShortcutId::AppEnvironments),
            run: Rc::new(move |cx: &mut App| {
                let collection_id = collection_id.clone();
                Actions::run(OpenEnvironments { collection_id }, window, cx);
            }),
        }
    }
}

fn entry(id: &str, label: String, icon: &'static str) -> Entry {
    Entry {
        id: id.to_owned().into(),
        label: label.into(),
        icon: Some(icon.into()),
        ..Entry::default()
    }
}

/// Requests and folders land at a collection's root, a target unless every row sits there.
fn move_menu(
    ctx: &Ctx,
    rows: Vec<Picked>,
    roots: &[bool],
    collections: &[CollectionSummary],
    cx: &App,
) -> MenuItem {
    let home = rows
        .first()
        .map(|r| r.collection_id.clone())
        .filter(|home| rows.iter().all(|r| &r.collection_id == home));
    let rows = Rc::new(rows);
    let options = collections
        .iter()
        .map(|c| {
            let there = rows
                .iter()
                .zip(roots)
                .all(|(r, root)| r.collection_id == c.id && *root);
            let (panel, rows, id) = (ctx.panel.clone(), rows.clone(), c.id.clone());
            let mut entry = entry(
                &format!("move-to-{}", c.id),
                c.name.clone(),
                "folder-library",
            );
            entry.icon = None;
            entry.disabled = there;
            RadioRow::Option(Box::new(RadioOption {
                entry,
                value: Some(c.id.clone().into()),
                rerun: true,
                run: Rc::new(move |cx: &mut App| {
                    let id = id.clone();
                    panel
                        .update(cx, |panel, cx| panel.move_to_collection(&rows, id, cx))
                        .ok();
                }),
            }))
        })
        .collect();
    let fresh = rows.clone();
    MenuItem::Submenu {
        entry: entry(
            "move-to-collection",
            t(cx, workbench::COLLECTION_MENU_MOVE_LABEL, &[]),
            "folder-library",
        ),
        items: vec![
            MenuItem::Radio {
                id: "move-to".into(),
                value: home.map(Into::into),
                items: options,
            },
            MenuItem::Separator,
            ctx.item(
                "move-to-new",
                t(cx, common::NEW_COLLECTION_LABEL, &[]),
                "new-folder",
                None,
                false,
                move |panel, cx| panel.move_to_new_collection(fresh.to_vec(), cx),
            ),
        ],
    }
}

fn delete_item(ctx: &Ctx, rows: Vec<Picked>, label: String) -> MenuItem {
    ctx.item(
        "delete",
        label,
        "trash",
        Some(ShortcutId::TreeDelete),
        true,
        move |panel, cx| panel.ask_delete(&rows, cx),
    )
}

/// The menu of one row.
pub(crate) fn for_row(
    ctx: &Ctx,
    row: &Row,
    collections: &[CollectionSummary],
    cx: &App,
) -> Vec<MenuItem> {
    let label = |message| t(cx, message, &[]);
    let rename = {
        let key = row.key.clone();
        ctx.item(
            "rename",
            label(common::ACTION_RENAME_LABEL),
            "edit",
            Some(ShortcutId::TreeRename),
            false,
            move |panel, cx| panel.begin_rename(key.clone(), cx),
        )
    };
    let duplicate = {
        let row = row.clone();
        ctx.item(
            "duplicate",
            label(common::ACTION_DUPLICATE_LABEL),
            "files",
            Some(ShortcutId::TreeDuplicate),
            false,
            move |panel, cx| panel.duplicate(&row, cx),
        )
    };
    let delete = delete_item(ctx, vec![row.picked()], label(common::ACTION_DELETE_LABEL));
    let movable = || {
        move_menu(
            ctx,
            vec![row.picked()],
            &[row.parent_id.is_none()],
            collections,
            cx,
        )
    };

    if row.kind == RowKind::Request {
        let open = {
            let row = row.clone();
            ctx.item(
                "open",
                label(common::ACTION_OPEN_LABEL),
                "go-to-file",
                Some(ShortcutId::TreeOpen),
                false,
                move |panel, cx| panel.open_request(&row, cx),
            )
        };
        let url = row.url.clone();
        let mut copy_url = ctx.item(
            "copy-url",
            label(studio::COMMON_COPY_URL_LABEL),
            "link",
            None,
            false,
            move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                let copied = t(cx, studio::COMMON_COPIED_URL_ANNOUNCE, &[]);
                announce(copied, cx);
            },
        );
        if let MenuItem::Item { entry, .. } = &mut copy_url {
            entry.disabled = row.url.is_empty();
        }
        return vec![
            open,
            MenuItem::Separator,
            rename,
            duplicate,
            copy_url,
            movable(),
            MenuItem::Separator,
            delete,
        ];
    }

    // Creating into a collection row means its root, into a folder row that folder.
    let folder = (row.kind == RowKind::Folder).then(|| row.id.clone());
    let into = |id: &str, message, icon, kind: &'static str| {
        let (collection_id, folder) = (row.collection_id.clone(), folder.clone());
        ctx.item(id, label(message), icon, None, false, move |panel, cx| {
            if kind == "grpc" {
                panel.create_grpc_item(collection_id.clone(), folder.clone(), cx);
            } else {
                panel.create_item(collection_id.clone(), folder.clone(), kind, cx);
            }
        })
    };
    let mut items = vec![
        into(
            "new-request",
            studio::API_COMMON_NEW_REQUEST_LABEL,
            "add",
            "request",
        ),
        into(
            "new-grpc-request",
            shared::GRPC_NEW_REQUEST_TITLE,
            "symbol-interface",
            "grpc",
        ),
        into(
            "new-folder",
            studio::API_COLLECTIONS_NEW_FOLDER_LABEL,
            "new-folder",
            "folder",
        ),
        MenuItem::Separator,
        rename,
    ];
    if row.kind == RowKind::Collection {
        let row = row.clone();
        items.extend([
            MenuItem::Separator,
            ctx.environments(Some(row.id.clone()), "variables", cx),
            ctx.item(
                "export",
                label(studio::API_COLLECTIONS_EXPORT_LABEL),
                "export",
                None,
                false,
                move |panel, cx| panel.export(&row, cx),
            ),
        ]);
    } else {
        items.extend([duplicate, movable()]);
    }
    items.extend([MenuItem::Separator, delete]);
    items
}

/// The menu of several selected rows; `delete_count` is what the delete question names.
pub(crate) fn for_selection(
    ctx: &Ctx,
    rows: &[Row],
    delete_count: usize,
    collections: &[CollectionSummary],
    cx: &App,
) -> Vec<MenuItem> {
    let picked: Vec<Picked> = rows.iter().map(Row::picked).collect();
    let mut items = Vec::new();
    if picked.iter().all(|r| r.kind != RowKind::Collection) {
        let roots: Vec<bool> = rows.iter().map(|r| r.parent_id.is_none()).collect();
        items.push(move_menu(ctx, picked.clone(), &roots, collections, cx));
        items.push(MenuItem::Separator);
    }
    let label = t(
        cx,
        studio::API_COLLECTIONS_DELETE_MANY_LABEL,
        &[("count", delete_count.into())],
    );
    items.push(delete_item(ctx, picked, label));
    items
}

/// The menu of the panel's empty space.
pub(crate) fn background(ctx: &Ctx, cx: &App) -> Vec<MenuItem> {
    vec![
        ctx.item(
            "new-collection",
            t(cx, common::NEW_COLLECTION_LABEL, &[]),
            "new-folder",
            None,
            false,
            |panel, cx| panel.create_collection(cx),
        ),
        ctx.item(
            "import-collection",
            t(cx, studio::API_COMMON_IMPORT_COLLECTION_LABEL, &[]),
            "cloud-download",
            Some(ShortcutId::AppImport),
            false,
            |panel, cx| panel.import(cx),
        ),
        MenuItem::Separator,
        ctx.environments(None, "environments", cx),
    ]
}

/// Asks before deleting `top`; a set says how many of each kind go.
pub(crate) fn confirm_delete(
    panel: &CollectionsPanel,
    dialog: &Entity<ConfirmDialog>,
    weak: WeakEntity<CollectionsPanel>,
    rows: &[Picked],
    cx: &mut App,
) {
    let (top, items) = panel.delete_plan(rows, cx);
    let Some(first) = top.first() else { return };
    let irreversible = t(cx, common::CONFIRM_IRREVERSIBLE_BODY, &[]);
    let (title, message) = if top.len() == 1 {
        // A folder and a collection take their subtree, which the question says.
        let (title, body) = match first.kind {
            RowKind::Collection => (
                common::DELETE_COLLECTION_CONFIRM_TITLE,
                studio::API_COLLECTIONS_DELETE_TREE_CONFIRM_BODY,
            ),
            RowKind::Folder => (
                studio::API_COLLECTIONS_DELETE_FOLDER_CONFIRM_TITLE,
                studio::API_COLLECTIONS_DELETE_TREE_CONFIRM_BODY,
            ),
            RowKind::Request => (
                studio::API_COLLECTIONS_DELETE_REQUEST_CONFIRM_TITLE,
                studio::API_COLLECTIONS_DELETE_REQUEST_CONFIRM_BODY,
            ),
        };
        let name = panel.name_of(first, cx);
        let body = t(cx, body, &[("name", name.into())]);
        (t(cx, title, &[]), join_sentences(&[&body, &irreversible]))
    } else {
        let counts: Vec<String> = [
            (RowKind::Request, studio::API_IMPORT_REPORT_REQUESTS_LABEL),
            (RowKind::Folder, studio::API_IMPORT_REPORT_FOLDERS_LABEL),
            (
                RowKind::Collection,
                studio::API_COLLECTIONS_DELETE_MANY_CONFIRM_COLLECTIONS_LABEL,
            ),
        ]
        .into_iter()
        .filter_map(|(kind, message)| {
            let count = top.iter().filter(|r| r.kind == kind).count();
            (count > 0).then(|| t(cx, message, &[("count", count.into())]))
        })
        .collect();
        let body = t(
            cx,
            studio::API_COLLECTIONS_DELETE_MANY_CONFIRM_BODY,
            &[("list", counts.join(", ").into())],
        );
        let direct = top.iter().filter(|r| r.kind != RowKind::Collection).count();
        let nested = (items.len() > direct).then(|| {
            t(
                cx,
                studio::API_COLLECTIONS_DELETE_MANY_CONFIRM_NESTED_BODY,
                &[],
            )
        });
        let open = tabs::has_open(&panel.tabs, &items, cx).then(|| {
            t(
                cx,
                studio::API_COLLECTIONS_DELETE_MANY_CONFIRM_OPEN_TABS_BODY,
                &[],
            )
        });
        let title = t(
            cx,
            studio::API_COLLECTIONS_DELETE_MANY_CONFIRM_TITLE,
            &[("count", top.len().into())],
        );
        let message = join_sentences(&[
            &body,
            nested.as_deref().unwrap_or_default(),
            open.as_deref().unwrap_or_default(),
            &irreversible,
        ]);
        (title, message)
    };
    let question = Question {
        title,
        message,
        confirm_label: t(cx, common::ACTION_DELETE_LABEL, &[]),
        tone: Tone::Danger,
        secondary_label: String::new(),
        run: None,
    };
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice == Choice::Confirm {
                    weak.update(cx, |panel, cx| panel.delete(&top, cx)).ok();
                }
            },
            cx,
        );
    });
}

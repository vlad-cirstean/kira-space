//! What the panel asks of the backend. Every write re-lists, so the tree cannot drift.

use kira_core::behaviour::action::held;
use std::collections::{HashMap, HashSet};

use gpui::{App, Context, Entity};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::{common, shared, studio};
use kira_query::client::{self, Call, CallError};
use kira_query::error::error_text;
use kira_query::key::Prefix;
use kira_studio::api::order::{Picked, RowKind, topmost};
use kira_studio::api::tree::{Row, collection_key, item_key, reveal_keys, subtree_ids};
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_CREATE_COLLECTION, COLLECTIONS_SERVICE_CREATE_GRPC_ITEM,
    COLLECTIONS_SERVICE_CREATE_ITEM, COLLECTIONS_SERVICE_DELETE_MANY, COLLECTIONS_SERVICE_EXPORT,
    COLLECTIONS_SERVICE_GET_GRPC_REQUEST, COLLECTIONS_SERVICE_GET_REQUEST,
    COLLECTIONS_SERVICE_IMPORT, COLLECTIONS_SERVICE_MOVE_ITEMS, COLLECTIONS_SERVICE_RENAME,
    COLLECTIONS_SERVICE_REORDER_COLLECTIONS, CollectionSummary, CollectionsCreateCollectionArgs,
    CollectionsCreateGrpcItemArgs, CollectionsCreateItemArgs, CollectionsDeleteManyArgs,
    CollectionsExportArgs, CollectionsImportArgs, CollectionsItemArgs, CollectionsMoveItemsArgs,
    CollectionsReorderCollectionsArgs, CollectionsTargetArgs, ExportReport,
    FILES_SERVICE_CHOOSE_OPEN_MANY, FILES_SERVICE_CHOOSE_SAVE, FileFilter, FilesChooseOpenArgs,
    FilesChooseSaveArgs,
};
use kira_wire::model::{CollectionItem, SavedGrpcRequest, SavedRequest};

use crate::panel::CollectionsPanel;
use crate::tabs;

/// Refetches what reads the collections.
pub(crate) fn refresh(cx: &mut App) {
    client::invalidate(&Prefix::service("CollectionsService"), cx);
}

impl CollectionsPanel {
    /// The strip's line: a failed import or export, else the last failed write.
    pub(crate) fn shown_error(&self) -> Option<&str> {
        self.transfer.error().or(self.error.as_deref())
    }

    /// Also drops an older transfer failure, so the newest one shows.
    pub(crate) fn set_error(&mut self, error: Option<String>) {
        self.transfer.reset();
        self.error = error;
    }

    /// Awaits `call`; a success re-lists and runs `done`, a failure shows on the strip.
    fn run<R: serde::de::DeserializeOwned + 'static>(
        &mut self,
        call: Call<R>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        self.answer(
            call,
            cx,
            |error, _| error_text(error),
            |this, value, cx| {
                this.set_error(None);
                refresh(cx);
                done(this, value, cx);
            },
        );
    }

    /// Awaits `call`; `failed` words the strip's line.
    fn answer<R: serde::de::DeserializeOwned + 'static>(
        &mut self,
        call: Call<R>,
        cx: &mut Context<Self>,
        failed: fn(&CallError, &App) -> String,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(value) => done(this, value, cx),
                    Err(error) => this.set_error(Some(failed(&error, cx))),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn fail(&mut self, error: &CallError, cx: &mut Context<Self>) {
        self.set_error(Some(error_text(error)));
        cx.notify();
    }

    pub(crate) fn create_collection(&mut self, cx: &mut Context<Self>) {
        self.run(new_collection(cx), cx, |this, made, _| {
            this.selection.only(&collection_key(&made.id));
        });
    }

    /// `kind` is `request` or `folder`.
    pub(crate) fn create_item(
        &mut self,
        collection_id: String,
        parent_id: Option<String>,
        kind: &str,
        cx: &mut Context<Self>,
    ) {
        let name = if kind == "folder" {
            t(cx, studio::API_COLLECTIONS_NEW_FOLDER_LABEL, &[])
        } else {
            t(cx, studio::API_COMMON_NEW_REQUEST_LABEL, &[])
        };
        let args = CollectionsCreateItemArgs {
            collection_id: collection_id.clone(),
            parent_id: parent_id.clone(),
            kind: kind.to_owned(),
            name,
            request: None,
        };
        let call = client::call(COLLECTIONS_SERVICE_CREATE_ITEM, (args,), cx);
        self.made_item(call, collection_id, parent_id, cx);
    }

    pub(crate) fn create_grpc_item(
        &mut self,
        collection_id: String,
        parent_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let args = CollectionsCreateGrpcItemArgs {
            collection_id: collection_id.clone(),
            parent_id: parent_id.clone(),
            name: t(cx, shared::GRPC_NEW_REQUEST_TITLE, &[]),
            request: None,
        };
        let call = client::call(COLLECTIONS_SERVICE_CREATE_GRPC_ITEM, (args,), cx);
        self.made_item(call, collection_id, parent_id, cx);
    }

    fn made_item(
        &mut self,
        call: Call<CollectionItem>,
        collection_id: String,
        parent_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.run(call, cx, move |this, made, cx| {
            this.reveal(&collection_id, parent_id.as_deref(), cx);
            this.selection.only(&item_key(&made.id));
        });
    }

    pub(crate) fn rename(&mut self, row: &Row, name: String, cx: &mut Context<Self>) {
        let target = if row.kind == RowKind::Collection {
            "collection"
        } else {
            "item"
        };
        let args = CollectionsTargetArgs {
            id: row.id.clone(),
            target: target.to_owned(),
            name,
        };
        let call = client::call(COLLECTIONS_SERVICE_RENAME, (args,), cx);
        self.run(call, cx, |_, (), _| {});
    }

    /// Requests and folders with their subtrees. A move into another collection file makes new
    /// rows, which tabs and the selection follow.
    pub(crate) fn move_items(&mut self, args: CollectionsMoveItemsArgs, cx: &mut Context<Self>) {
        self.move_then(args, cx, |_, _| {});
    }

    fn move_then(
        &mut self,
        args: CollectionsMoveItemsArgs,
        cx: &mut Context<Self>,
        after: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let (ids, collection_id, parent_id) = (
            args.item_ids.clone(),
            args.collection_id.clone(),
            args.parent_id.clone(),
        );
        let call = client::call(COLLECTIONS_SERVICE_MOVE_ITEMS, (args,), cx);
        self.run(call, cx, move |this, moved, cx| {
            let moved: HashMap<String, String> = moved.into_iter().collect();
            tabs::remap(&this.tabs, &moved, cx);
            this.reveal(&collection_id, parent_id.as_deref(), cx);
            let keys = ids
                .iter()
                .map(|id| item_key(moved.get(id).unwrap_or(id)))
                .collect();
            this.selection.many(keys);
            after(this, cx);
        });
    }

    pub(crate) fn move_to_collection(
        &mut self,
        rows: &[Picked],
        collection_id: String,
        cx: &mut Context<Self>,
    ) {
        self.move_items(to_root(rows, collection_id), cx);
    }

    pub(crate) fn move_to_new_collection(&mut self, rows: Vec<Picked>, cx: &mut Context<Self>) {
        self.run(new_collection(cx), cx, move |this, made, cx| {
            let key = collection_key(&made.id);
            this.move_then(to_root(&rows, made.id), cx, move |this, cx| {
                this.begin_rename(key, cx);
            });
        });
    }

    pub(crate) fn reorder_collections(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let args = CollectionsReorderCollectionsArgs { ids };
        let call = client::call(COLLECTIONS_SERVICE_REORDER_COLLECTIONS, (args,), cx);
        self.run(call, cx, |_, (), _| {});
    }

    /// The topmost of `rows` and every item id their delete removes.
    pub(crate) fn delete_plan(&self, rows: &[Picked], cx: &App) -> (Vec<Picked>, HashSet<String>) {
        let items = self.items(cx);
        let top = topmost(rows, items);
        let ids = top.iter().flat_map(|row| subtree_ids(row, items)).collect();
        (top, ids)
    }

    pub(crate) fn delete(&mut self, top: &[Picked], cx: &mut Context<Self>) {
        let ids = |collections: bool| {
            top.iter()
                .filter(|r| (r.kind == RowKind::Collection) == collections)
                .map(|r| r.id.clone())
                .collect::<Vec<_>>()
        };
        let args = CollectionsDeleteManyArgs {
            collection_ids: ids(true),
            item_ids: ids(false),
        };
        let call = client::call(COLLECTIONS_SERVICE_DELETE_MANY, (args,), cx);
        self.run(call, cx, |_, (), _| {});
    }

    pub(crate) fn duplicate(&mut self, row: &Row, cx: &mut Context<Self>) {
        let name = t(
            cx,
            studio::API_COLLECTIONS_COPY_NAME_LABEL,
            &[("name", row.name.clone().into())],
        );
        let (collection_id, parent_id) = (row.collection_id.clone(), row.parent_id.clone());
        let item = CollectionsItemArgs {
            item_id: row.id.clone(),
        };
        if row.kind == RowKind::Folder {
            let args = CollectionsCreateItemArgs {
                collection_id,
                parent_id,
                kind: "folder".to_owned(),
                name,
                request: None,
            };
            let call = client::call(COLLECTIONS_SERVICE_CREATE_ITEM, (args,), cx);
            self.run(call, cx, |_, _, _| {});
        } else if row.grpc {
            let saved = client::call(COLLECTIONS_SERVICE_GET_GRPC_REQUEST, (item,), cx);
            self.answer(saved, cx, saved_gone, move |this, request, cx| {
                let args = CollectionsCreateGrpcItemArgs {
                    collection_id,
                    parent_id,
                    name,
                    request: Some(request),
                };
                let call = client::call(COLLECTIONS_SERVICE_CREATE_GRPC_ITEM, (args,), cx);
                this.run(call, cx, |_, _, _| {});
            });
        } else {
            let saved = client::call(COLLECTIONS_SERVICE_GET_REQUEST, (item,), cx);
            self.answer(saved, cx, saved_gone, move |this, request, cx| {
                let args = CollectionsCreateItemArgs {
                    collection_id,
                    parent_id,
                    kind: "request".to_owned(),
                    name,
                    request: Some(request),
                };
                let call = client::call(COLLECTIONS_SERVICE_CREATE_ITEM, (args,), cx);
                this.run(call, cx, |_, _, _| {});
            });
        }
    }

    /// A row deleted since the listing opens empty under its name, ready to save anew.
    pub(crate) fn open_request(&mut self, row: &Row, cx: &mut Context<Self>) {
        let kind = if row.grpc { tabs::GRPC } else { tabs::HTTP };
        if tabs::activate_bound(&self.tabs, kind, &row.id, cx) {
            return;
        }
        let args = CollectionsItemArgs {
            item_id: row.id.clone(),
        };
        let (id, name) = (row.id.clone(), row.name.clone());
        if row.grpc {
            let call = client::call(COLLECTIONS_SERVICE_GET_GRPC_REQUEST, (args,), cx);
            let bind =
                |tabs: &Entity<TabsStore>, id: &str, name: &str, saved: Option<_>, cx: &mut App| {
                    match saved {
                        Some::<SavedGrpcRequest>(saved) => {
                            tabs::open_saved(tabs, tabs::GRPC, id, name, &saved, cx)
                        }
                        None => tabs::open_saved(tabs, tabs::GRPC, id, name, &(), cx),
                    }
                };
            self.open_loaded(call, kind, id, name, bind, cx);
        } else {
            let call = client::call(COLLECTIONS_SERVICE_GET_REQUEST, (args,), cx);
            let bind = |tabs: &Entity<TabsStore>,
                        id: &str,
                        name: &str,
                        saved: Option<SavedRequest>,
                        cx: &mut App| {
                tabs::open_saved_http(tabs, id, name, &saved.unwrap_or_default(), cx)
            };
            self.open_loaded(call, kind, id, name, bind, cx);
        }
    }

    fn open_loaded<R: serde::de::DeserializeOwned + 'static>(
        &mut self,
        call: Call<R>,
        kind: &'static str,
        id: String,
        name: String,
        bind: impl Fn(&Entity<TabsStore>, &str, &str, Option<R>, &mut App) -> serde_json::Result<()>
        + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let loaded = call.wait().await;
            this.update(cx, |this, cx| {
                // Another open of the same row may have landed while this one loaded.
                if tabs::activate_bound(&this.tabs, kind, &id, cx) {
                    return;
                }
                let opened = match loaded {
                    Ok(saved) => bind(&this.tabs, &id, &name, Some(saved), cx),
                    Err(CallError::Remote(error)) if error.code == "E_NOT_FOUND" => {
                        bind(&this.tabs, &id, &name, None, cx)
                    }
                    Err(error) => return this.fail(&error, cx),
                };
                match opened {
                    Ok(()) => this.set_error(None),
                    Err(error) => this.set_error(Some(error.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Imports the chosen Postman files. Only paths cross: the backend reads them.
    pub(crate) fn import_curl(&mut self, cx: &mut Context<Self>) {
        let (handle, key, tabs) = (self.window, self.win_key.clone(), self.tabs.clone());
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    crate::http::open_import(&key, tabs, window, cx)
                })
                .ok();
        });
    }

    pub(crate) fn dynamic_values(&mut self, cx: &mut Context<Self>) {
        let (handle, key) = (self.window, self.win_key.clone());
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    crate::http::open_dynamic_values(&key, window, cx);
                })
                .ok();
        });
    }

    pub(crate) fn import(&mut self, cx: &mut Context<Self>) {
        let args = FilesChooseOpenArgs {
            title: t(cx, studio::API_COLLECTIONS_IMPORT_TITLE, &[]),
            filters: vec![FileFilter {
                name: t(cx, studio::API_COLLECTIONS_POSTMAN_FILTER_LABEL, &[]),
                extensions: vec!["json".to_owned()],
            }],
        };
        // One transfer at a time: overlapping imports would interleave their reports.
        self.after_dialog(
            move |cx| client::call(FILES_SERVICE_CHOOSE_OPEN_MANY, (args,), cx),
            |c, cx| {
                let paths: Vec<String> = c.files.into_iter().map(|f| f.path).collect();
                (!c.canceled && !paths.is_empty()).then(|| {
                    let args = CollectionsImportArgs { paths };
                    client::call(COLLECTIONS_SERVICE_IMPORT, (args,), cx)
                })
            },
            // A partial import's rows must show too.
            |result, cx| {
                if !matches!(result, Ok(None)) {
                    refresh(cx);
                }
            },
            |this, result, cx| {
                this.set_error(None);
                if let Some(first) = result.files.iter().find_map(|f| f.collection.as_ref()) {
                    let key = collection_key(&first.collection_id);
                    this.expand(&key, cx);
                    this.selection.only(&key);
                }
                this.report = Some(result);
            },
            cx,
        );
    }

    /// Writes Postman v2.1; secrets export without values and gRPC requests are skipped.
    pub(crate) fn export(&mut self, row: &Row, cx: &mut Context<Self>) {
        let args = FilesChooseSaveArgs {
            default_name: format!("{}.postman_collection.json", row.name),
        };
        let collection_id = row.id.clone();
        self.after_dialog(
            move |cx| client::call(FILES_SERVICE_CHOOSE_SAVE, (args,), cx),
            |c, cx| {
                let path = c.file_path.filter(|p| !c.canceled && !p.is_empty())?;
                let args = CollectionsExportArgs {
                    collection_id,
                    path,
                };
                Some(client::call(COLLECTIONS_SERVICE_EXPORT, (args,), cx))
            },
            |_, _| {},
            |this, report, cx| {
                this.set_error(None);
                this.export_warning = export_warning(&report, cx);
            },
            cx,
        );
    }

    /// Asks through a file dialog, then makes the call `next` builds from the answer; a dismissed
    /// dialog ends it with no call. Refused while a transfer runs, and then no dialog opens. Both
    /// calls run to their end without the panel; `landed` hears every end.
    fn after_dialog<C, R>(
        &mut self,
        choose: impl FnOnce(&mut App) -> Call<C> + 'static,
        next: impl FnOnce(C, &mut App) -> Option<Call<R>> + 'static,
        landed: impl FnOnce(&Result<Option<R>, CallError>, &mut App) + 'static,
        done: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) where
        C: serde::de::DeserializeOwned + 'static,
        R: serde::de::DeserializeOwned + 'static,
    {
        self.transfer.run(
            cx,
            |this: &mut Self| &mut this.transfer,
            move |cx| {
                let chosen = choose(cx);
                let work = cx.spawn(async move |_, cx| {
                    let answer = chosen.wait().await?;
                    match cx.update(|cx| next(answer, cx)) {
                        Some(call) => call.wait().await.map(Some),
                        None => Ok(None),
                    }
                });
                held(cx, work, landed)
            },
            |result, this, cx| {
                if let Some(result) = result {
                    done(this, result, cx);
                }
            },
        );
    }

    fn reveal(&mut self, collection_id: &str, parent: Option<&str>, cx: &mut Context<Self>) {
        for key in reveal_keys(collection_id, parent, self.items(cx)) {
            self.expand(&key, cx);
        }
    }
}

/// A request is read ahead of a write, and may have been deleted since the listing.
fn saved_gone(error: &CallError, cx: &App) -> String {
    match error {
        CallError::Remote(error) if error.code == "E_NOT_FOUND" => {
            t(cx, studio::API_COLLECTIONS_REQUEST_GONE_ERROR, &[])
        }
        error => error_text(error),
    }
}

fn to_root(rows: &[Picked], collection_id: String) -> CollectionsMoveItemsArgs {
    CollectionsMoveItemsArgs {
        item_ids: rows.iter().map(|r| r.id.clone()).collect(),
        collection_id,
        parent_id: None,
        before_id: None,
    }
}

fn new_collection(cx: &mut App) -> Call<CollectionSummary> {
    let args = CollectionsCreateCollectionArgs {
        name: t(cx, common::NEW_COLLECTION_LABEL, &[]),
    };
    client::call(COLLECTIONS_SERVICE_CREATE_COLLECTION, (args,), cx)
}

fn export_warning(report: &ExportReport, cx: &App) -> Option<String> {
    let mut notes = Vec::new();
    for (count, message) in [
        (
            report.secret_count,
            studio::API_COLLECTIONS_EXPORT_SECRETS_BODY,
        ),
        (
            report.skipped_grpc,
            studio::API_COLLECTIONS_EXPORT_SKIPPED_GRPC_BODY,
        ),
    ] {
        if count > 0 {
            notes.push(t(cx, message, &[("count", count.into())]));
        }
    }
    let notes: Vec<&str> = notes.iter().map(String::as_str).collect();
    (!notes.is_empty()).then(|| join_sentences(&notes))
}

//! The schema tree of every connection: what is cached, expanded and in flight. One entity for the
//! app.

mod rows;

use std::collections::HashMap;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use kira_backend::CallError;
use kira_core::stores::Shared;
use kira_query::error::error_text;
use kira_query::{client, hub};
use kira_wire::bridge::{
    FILTERS_SERVICE_LIST, FiltersListArgs, TREE_SERVICE_CHILDREN, TREE_SERVICE_INVALIDATE,
    TreeChildrenArgs, TreeInvalidateArgs,
};
use kira_wire::channels::{
    CONNECTION_FILTERS_CHANGED, CONNECTION_METADATA_INVALIDATED, CONNECTION_STATE,
    CONNECTIONS_CHANGED,
};
use kira_wire::model::TreeNode;

pub use rows::{Cache, Rows, TreeRow, group_parent, row_key};

use crate::connections::Connections;

#[derive(Default)]
pub struct Tree {
    cache: Cache,
    query: String,
    selected: Option<String>,
    /// Bumped when a connection's state is dropped: a load in flight must not write back.
    epochs: HashMap<String, u64>,
    /// Per row, so only the latest load writes.
    loads: HashMap<String, u64>,
    /// Bumped by a collapse, so it sticks over a connect still pending.
    collapses: HashMap<String, u64>,
    followed: Vec<Subscription>,
}

impl Tree {
    pub fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(held) = Shared::<Self>::try_get(cx) {
            return held;
        }
        let entity = cx.new(|cx| {
            let mut tree = Self::default();
            tree.follow(cx);
            tree
        });
        Shared::install(entity.clone(), cx);
        entity
    }

    pub fn rows(&self, connections: &Connections) -> Rows {
        rows::build(
            connections.records(),
            |id| connections.state(id).cloned(),
            &self.cache,
            &self.query,
        )
    }

    /// The cached children of a row, whether or not it is expanded.
    pub fn children(&self, connection_id: &str, path: &str) -> Option<&[TreeNode]> {
        self.cache
            .children
            .get(&row_key(connection_id, path))
            .map(Vec::as_slice)
    }

    pub fn set_query(&mut self, text: &str, cx: &mut Context<Self>) {
        let query = text.trim().to_lowercase();
        if query != self.query {
            self.query = query;
            cx.notify();
        }
    }

    /// The search behind the rows' `matched`, trimmed and lower-cased.
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn select(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(key) {
            self.selected = Some(key.to_owned());
            cx.notify();
        }
    }

    /// A failed tree action shows on its row, as a failed load does.
    pub fn report(
        &mut self,
        connection_id: &str,
        path: &str,
        error: &CallError,
        cx: &mut Context<Self>,
    ) {
        self.report_message(connection_id, path, error_text(error), cx);
    }

    pub fn report_message(
        &mut self,
        connection_id: &str,
        path: &str,
        message: String,
        cx: &mut Context<Self>,
    ) {
        self.cache
            .errors
            .insert(row_key(connection_id, path), message);
        cx.notify();
    }

    fn epoch(&self, connection_id: &str) -> u64 {
        self.epochs.get(connection_id).copied().unwrap_or(0)
    }

    pub fn load_children(
        &mut self,
        connection_id: &str,
        path: &str,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let key = row_key(connection_id, path);
        let epoch = self.epoch(connection_id);
        let token = self.loads.entry(key.clone()).or_default();
        *token += 1;
        let token = *token;
        self.cache.loading.insert(key.clone());
        self.cache.errors.remove(&key);
        cx.notify();
        let call = client::call(
            TREE_SERVICE_CHILDREN,
            (TreeChildrenArgs {
                connection_id: connection_id.to_owned(),
                path: path.to_owned(),
                refresh: false,
            },),
            cx,
        );
        let connection_id = connection_id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if this.loads.get(&key) != Some(&token) {
                    return;
                }
                this.cache.loading.remove(&key);
                if this.epoch(&connection_id) == epoch {
                    match result {
                        Ok(answer) => {
                            this.cache.children.insert(key, answer.nodes);
                        }
                        Err(error) => {
                            this.cache.errors.insert(key, error_text(&error));
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
    }

    /// Expanding under a disconnected connection connects it first.
    pub fn expand(&mut self, connection_id: &str, path: &str, cx: &mut Context<Self>) {
        let key = row_key(connection_id, path);
        if self.cache.loading.contains(&key) {
            return;
        }
        let intent = self.collapses.get(&key).copied().unwrap_or(0);
        let connections = Connections::shared(cx);
        let connect = (connections.read(cx).status(connection_id) != "connected").then(|| {
            self.cache.loading.insert(key.clone());
            cx.notify();
            connections.update(cx, |c, cx| c.connect(connection_id, cx))
        });
        let (connection_id, path) = (connection_id.to_owned(), path.to_owned());
        cx.spawn(async move |this, cx| {
            if let Some(connect) = connect {
                let result = connect.await;
                let go = this.update(cx, |this, cx| {
                    this.cache.loading.remove(&key);
                    if let Err(error) = &result {
                        this.report(&connection_id, &path, error, cx);
                    }
                    cx.notify();
                    result.is_ok() && connections.read(cx).status(&connection_id) == "connected"
                });
                if !go.unwrap_or(false) {
                    return;
                }
            }
            let Ok(filters) = this.update(cx, |this, cx| {
                (!this.cache.visibility.contains_key(&connection_id)).then(|| {
                    client::call(
                        FILTERS_SERVICE_LIST,
                        (FiltersListArgs {
                            connection_id: connection_id.clone(),
                        },),
                        cx,
                    )
                })
            }) else {
                return;
            };
            if let Some(filters) = filters {
                let result = filters.wait().await;
                let stored = this.update(cx, |this, cx| match result {
                    Ok(visibility) => {
                        this.cache
                            .visibility
                            .entry(connection_id.clone())
                            .or_insert(visibility);
                        true
                    }
                    Err(error) => {
                        this.report(&connection_id, &path, &error, cx);
                        false
                    }
                });
                if !stored.unwrap_or(false) {
                    return;
                }
            }
            let load = this.update(cx, |this, cx| {
                if this.collapses.get(&key).copied().unwrap_or(0) != intent {
                    return None;
                }
                this.cache.expanded.insert(key.clone());
                cx.notify();
                (!this.cache.children.contains_key(&key))
                    .then(|| this.load_children(&connection_id, &path, cx))
            });
            if let Ok(Some(load)) = load {
                load.await;
            }
        })
        .detach();
    }

    pub fn collapse(&mut self, connection_id: &str, path: &str, cx: &mut Context<Self>) {
        let key = row_key(connection_id, path);
        *self.collapses.entry(key.clone()).or_default() += 1;
        self.cache.expanded.remove(&key);
        cx.notify();
    }

    /// A group folder has no adapter path: it only opens and closes what is already fetched.
    pub fn toggle_group(&mut self, connection_id: &str, path: &str, cx: &mut Context<Self>) {
        let key = row_key(connection_id, path);
        if !self.cache.expanded.remove(&key) {
            self.cache.expanded.insert(key);
        }
        cx.notify();
    }

    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.cache.expanded.clear();
        cx.notify();
    }

    /// Drops the adapter's cache of `path`, or of the whole connection.
    fn invalidate(
        &mut self,
        connection_id: &str,
        path: Option<&str>,
        cx: &mut Context<Self>,
    ) -> kira_backend::Call<()> {
        client::call(
            TREE_SERVICE_INVALIDATE,
            (TreeInvalidateArgs {
                connection_id: connection_id.to_owned(),
                path: path.map(str::to_owned),
            },),
            cx,
        )
    }

    /// Reads one row again and leaves it open.
    pub fn refresh(&mut self, connection_id: &str, path: &str, cx: &mut Context<Self>) {
        let epoch = self.epoch(connection_id);
        self.cache.expanded.insert(row_key(connection_id, path));
        let call = self.invalidate(connection_id, Some(path), cx);
        let (connection_id, path) = (connection_id.to_owned(), path.to_owned());
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.report(&connection_id, &path, &error, cx);
                } else if this.epoch(&connection_id) == epoch {
                    this.load_children(&connection_id, &path, cx).detach();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Drops one object's cached row: a leaf has no listing to read.
    pub fn refresh_object(&mut self, connection_id: &str, path: &str, cx: &mut Context<Self>) {
        let call = self.invalidate(connection_id, Some(path), cx);
        let (connection_id, path) = (connection_id.to_owned(), path.to_owned());
        cx.spawn(async move |this, cx| {
            if let Err(error) = call.wait().await {
                this.update(cx, |this, cx| {
                    this.report(&connection_id, &path, &error, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn refresh_connection(&mut self, connection_id: &str, cx: &mut Context<Self>) {
        let epoch = self.epoch(connection_id);
        let call = self.invalidate(connection_id, None, cx);
        let connection_id = connection_id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.report(&connection_id, "", &error, cx);
                } else if this.epoch(&connection_id) == epoch {
                    this.reload_expanded(&connection_id, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Reads every expanded path again, parents first and one at a time.
    fn reload_expanded(&mut self, connection_id: &str, cx: &mut Context<Self>) {
        let prefix = row_key(connection_id, "");
        let mut paths: Vec<String> = self
            .cache
            .expanded
            .iter()
            .filter_map(|k| k.strip_prefix(&prefix))
            .filter(|path| !path.contains('#'))
            .map(str::to_owned)
            .collect();
        paths.sort_by_key(|path| path.split('/').count());
        let connection_id = connection_id.to_owned();
        cx.spawn(async move |this, cx| {
            for path in paths {
                let Ok(load) =
                    this.update(cx, |this, cx| this.load_children(&connection_id, &path, cx))
                else {
                    return;
                };
                load.await;
            }
        })
        .detach();
    }

    fn drop_connection(&mut self, connection_id: &str) {
        *self.epochs.entry(connection_id.to_owned()).or_default() += 1;
        let prefix = row_key(connection_id, "");
        let kept = |key: &String| !key.starts_with(&prefix);
        self.cache.children.retain(|k, _| kept(k));
        self.cache.expanded.retain(kept);
        self.cache.loading.retain(kept);
        self.cache.errors.retain(|k, _| kept(k));
        self.cache.visibility.remove(connection_id);
        if self.selected.as_ref().is_some_and(|k| !kept(k)) {
            self.selected = None;
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let tree = cx.entity().downgrade();
        let (invalidated, filtered, changed) = (tree.clone(), tree.clone(), tree.clone());
        self.followed = vec![
            hub::subscribe(CONNECTION_METADATA_INVALIDATED, cx, move |push, cx| {
                if let Ok(id) = push.payload {
                    invalidated
                        .update(cx, |this, cx| this.reload_expanded(&id, cx))
                        .ok();
                }
            }),
            hub::subscribe(CONNECTION_FILTERS_CHANGED, cx, move |push, cx| {
                if let Ok(event) = push.payload {
                    filtered
                        .update(cx, |this, cx| {
                            this.cache
                                .visibility
                                .insert(event.connection_id.clone(), event.visibility);
                            this.reload_expanded(&event.connection_id, cx);
                            cx.notify();
                        })
                        .ok();
                }
            }),
            hub::subscribe(CONNECTIONS_CHANGED, cx, move |push, cx| {
                let Ok(records) = push.payload else { return };
                changed
                    .update(cx, |this, cx| {
                        let cache = &this.cache;
                        let gone: Vec<String> = cache
                            .children
                            .keys()
                            .chain(&cache.expanded)
                            .chain(&cache.loading)
                            .chain(cache.errors.keys())
                            .filter_map(|k| k.split_once('|'))
                            .map(|(id, _)| id)
                            .filter(|id| !records.iter().any(|r| r.id == *id))
                            .map(str::to_owned)
                            .collect();
                        for id in gone {
                            this.drop_connection(&id);
                        }
                        cx.notify();
                    })
                    .ok();
            }),
            // A disconnected connection's copy is stale; `connecting` and `error` keep it.
            hub::subscribe(CONNECTION_STATE, cx, move |push, cx| {
                if let Ok(state) = push.payload
                    && state.status == "disconnected"
                {
                    tree.update(cx, |this, cx| {
                        this.drop_connection(&state.connection_id);
                        cx.notify();
                    })
                    .ok();
                }
            }),
        ];
    }
}

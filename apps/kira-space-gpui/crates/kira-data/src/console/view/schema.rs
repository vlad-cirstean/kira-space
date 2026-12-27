//! What the console's language knows: the connection's DDL document, else its cached columns, and
//! the names the tree has loaded.

use std::rc::Rc;

use gpui::{App, Context, Subscription};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::Connections;
use kira_studio::api::template::encode_component;
use kira_studio::sql::{DdlSchema, SqlDialect, parse_ddl};
use kira_studio::tree::Tree;
use kira_wire::bridge::{
    SCHEMA_SERVICE_GET, SchemaGetArgs, TREE_SERVICE_SCHEMA_COLUMNS, TreeDescribeArgs,
};
use kira_wire::model::ConnectionDdl;
use kira_wire::tree::SchemaColumnsResult;

use super::ConsoleView;
use crate::console::{ConsoleLanguage, MongoNames, TreeNames, ddl_from_columns, tree_names};
use crate::field_sample::FieldSample;

/// A query and its redraw.
pub(in crate::console) type Held<R> = Option<(Query<R>, Subscription)>;

#[derive(Default)]
pub(crate) struct Schema {
    ddl: Held<ConnectionDdl>,
    /// Columns of `names.container`, asked once its connection is up.
    columns: Held<SchemaColumnsResult>,
    columns_of: String,
    names: TreeNames,
    /// The effective schema, and the addresses of the answers it was built from.
    built: ((usize, usize), Rc<DdlSchema>),
    /// What the editor's language holds.
    served: Rc<DdlSchema>,
}

pub(in crate::console) fn hold<A: serde::Serialize + 'static, R, V: 'static>(
    key: Result<Key<A, R>, serde_json::Error>,
    cx: &mut Context<V>,
) -> Held<R>
where
    R: serde::de::DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    let query = Query::new(&key.ok()?, Keep::Idle, cx);
    let watch = query.observe(cx);
    Some((query, watch))
}

impl ConsoleView {
    /// Reads the document of a SQL connection. Completion works without it.
    pub(super) fn read_ddl(&mut self, cx: &mut Context<Self>) {
        if SqlDialect::of_kind(&self.kind).is_none() {
            return;
        }
        let args = SchemaGetArgs {
            connection_id: self.connection_id.clone(),
        };
        self.schema.ddl = hold(Key::new(SCHEMA_SERVICE_GET, &(args,)), cx);
    }

    /// Renews what the tree and the connection decide, then the editor's language if it changed.
    pub(super) fn refresh_names(&mut self, cx: &mut Context<Self>) {
        let connections = Connections::shared(cx);
        let tree = Tree::shared(cx);
        let names = {
            let connections = connections.read(cx);
            let database = connections
                .record(&self.connection_id)
                .and_then(|c| c.database.clone());
            tree_names(
                &tree.read(cx).rows(connections).rows,
                &self.connection_id,
                &self.path,
                &self.kind,
                database.as_deref(),
            )
        };
        let changed = names != self.schema.names;
        self.schema.names = names;
        let container = self.schema.names.container.clone();
        if container != self.schema.columns_of
            && !container.is_empty()
            && SqlDialect::of_kind(&self.kind).is_some()
            && self.connected(cx)
        {
            let args = TreeDescribeArgs {
                connection_id: self.connection_id.clone(),
                path: container.clone(),
                refresh: false,
                tab_id: None,
            };
            self.schema.columns = hold(Key::new(TREE_SERVICE_SCHEMA_COLUMNS, &(args,)), cx);
            self.schema.columns_of = container;
        }
        if changed {
            self.serve_language(cx);
        }
        cx.notify();
    }

    /// The document's tables, else the cached columns.
    fn ddl_schema(&mut self, cx: &mut Context<Self>) -> Rc<DdlSchema> {
        let held = &self.schema;
        let document = held.ddl.as_ref().and_then(|(q, _)| q.state(cx).data);
        let columns = held.columns.as_ref().and_then(|(q, _)| q.state(cx).data);
        let from = (
            document.map_or(0, |d| std::ptr::from_ref(d) as usize),
            columns.map_or(0, |c| std::ptr::from_ref(c) as usize),
        );
        if from != held.built.0 {
            let parsed = SqlDialect::of_kind(&self.kind)
                .zip(document)
                .map(|(dialect, d)| parse_ddl(dialect, &d.ddl))
                .filter(|schema| !schema.tables.is_empty());
            let schema = parsed.unwrap_or_else(|| {
                columns.map_or_else(DdlSchema::default, |c| ddl_from_columns(&c.relations))
            });
            self.schema.built = (from, Rc::new(schema));
        }
        self.schema.built.1.clone()
    }

    /// Hands the editor the schema a query answered with since it was last served.
    pub(super) fn schema_answered(&mut self, cx: &mut Context<Self>) {
        if !Rc::ptr_eq(&self.ddl_schema(cx), &self.schema.served) {
            self.serve_language(cx);
        }
    }

    pub(super) fn language(&mut self, cx: &mut Context<Self>) -> Option<ConsoleLanguage> {
        // Recorded for every kind: `schema_answered` serves again while the two differ.
        self.schema.served = self.ddl_schema(cx);
        Some(match self.kind.as_str() {
            "mongodb" => ConsoleLanguage::Mongo(self.mongo_names(cx)),
            "redis" => ConsoleLanguage::Redis,
            kind => {
                let dialect = SqlDialect::of_kind(kind)?;
                ConsoleLanguage::Sql {
                    dialect,
                    schema: self.schema.served.clone(),
                    relations: self.schema.names.relations.clone(),
                }
            }
        })
    }

    fn mongo_names(&self, cx: &App) -> MongoNames {
        let names = &self.schema.names;
        let sampled = |collection: &String| {
            let segment = encode_component(collection);
            let path = format!("{}/collection:{segment}", names.container);
            let fields = FieldSample::of(&self.connection_id, &path, cx);
            (!fields.is_empty()).then(|| (collection.clone(), fields.to_vec()))
        };
        MongoNames {
            collections: names.collections.clone(),
            fields: names.collections.iter().filter_map(sampled).collect(),
        }
    }
}

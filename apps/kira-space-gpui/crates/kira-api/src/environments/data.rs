//! The reads behind the Variables views and their refresh. A push names what changed; every
//! variable read is re-asked, so no row can stay stale.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{App, Context, Subscription};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_studio::environments::matrix::{Matrix, Owner};
use kira_wire::agentapi::EnvView;
use kira_wire::bridge::{
    API_CONFIG_SERVICE_VIEW, ApiConfigView, COLLECTIONS_SERVICE_LIST, CollectionSummary,
    CollectionsTree, ENVIRONMENTS_SERVICE_AGENT_ACCESS, ENVIRONMENTS_SERVICE_LIST,
    VARIABLES_SERVICE_LIST, VariablesScopeArgs,
};
use kira_wire::channels::{API_DATA_CHANGED, ENVIRONMENTS_CHANGED};
use kira_wire::model::{CollectionItem, Environment, Variable, VariableScope};

/// Re-asks every read the backend's variables feed.
pub(crate) fn refresh(cx: &mut App) {
    for service in [
        "VariablesService",
        "EnvironmentsService",
        "ApiConfigService",
    ] {
        client::invalidate(&Prefix::service(service), cx);
    }
}

/// Follows the backend's pushes while the subscriptions are held.
pub(crate) fn follow(cx: &mut App) -> [Subscription; 2] {
    [
        hub::subscribe(API_DATA_CHANGED, cx, |_, cx| refresh(cx)),
        hub::subscribe(ENVIRONMENTS_CHANGED, cx, |_, cx| refresh(cx)),
    ]
}

/// The reads of one view, kept while it lives.
pub(crate) struct EnvData {
    environments: Option<Query<Vec<Environment>>>,
    collections: Option<Query<CollectionsTree>>,
    config: Option<Query<ApiConfigView>>,
    access: Option<Query<Vec<EnvView>>>,
    variables: HashMap<String, Query<Vec<Variable>>>,
    subscriptions: Vec<Subscription>,
    built: RefCell<Option<(Inputs, Rc<Matrix>)>>,
}

/// What a matrix is built from: it stands while these compare equal.
#[derive(PartialEq)]
struct Inputs {
    picked: String,
    environments: Vec<Environment>,
    collection: Option<CollectionSummary>,
    config: Option<ApiConfigView>,
    access: Option<Vec<EnvView>>,
    variables: HashMap<String, Vec<Variable>>,
}

impl EnvData {
    pub(crate) fn new<V: 'static>(cx: &mut Context<V>) -> Self {
        let environments = Key::new(ENVIRONMENTS_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let collections = Key::new(COLLECTIONS_SERVICE_LIST, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let config = Key::new(API_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let access = Key::new(ENVIRONMENTS_SERVICE_AGENT_ACCESS, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> = follow(cx).into();
        subscriptions.extend(environments.as_ref().map(|q| q.observe(cx)));
        subscriptions.extend(collections.as_ref().map(|q| q.observe(cx)));
        subscriptions.extend(config.as_ref().map(|q| q.observe(cx)));
        subscriptions.extend(access.as_ref().map(|q| q.observe(cx)));
        Self {
            environments,
            collections,
            config,
            access,
            variables: HashMap::new(),
            subscriptions,
            built: RefCell::new(None),
        }
    }

    pub(crate) fn environments<'a>(&'a self, cx: &'a App) -> &'a [Environment] {
        self.environments
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn collections<'a>(&'a self, cx: &'a App) -> &'a [CollectionSummary] {
        self.collections
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(&[], |tree| tree.collections.as_slice())
    }

    pub(crate) fn items<'a>(&'a self, cx: &'a App) -> &'a [CollectionItem] {
        self.collections
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map_or(&[], |tree| tree.items.as_slice())
    }

    /// Whether the tree, read and current, has no row `id`: the item is gone.
    pub(crate) fn orphaned(&self, id: &str, cx: &App) -> bool {
        let Some(state) = self.collections.as_ref().map(|q| q.state(cx)) else {
            return false;
        };
        !state.refreshing
            && state
                .data
                .is_some_and(|tree| tree.items.iter().all(|item| item.id != id))
    }

    pub(crate) fn config<'a>(&'a self, cx: &'a App) -> Option<&'a ApiConfigView> {
        self.config.as_ref().and_then(|q| q.state(cx).data)
    }

    /// The default collection: the picked one, else the first.
    pub(crate) fn collection<'a>(
        &'a self,
        picked: &str,
        cx: &'a App,
    ) -> Option<&'a CollectionSummary> {
        let all = self.collections(cx);
        all.iter().find(|c| c.id == picked).or_else(|| all.first())
    }

    /// Asks for the rows of every owner the table shows; call before [`EnvData::matrix`].
    pub(crate) fn ensure<V: 'static>(&mut self, picked: &str, cx: &mut Context<V>) {
        let mut wanted: Vec<(VariableScope, String)> = self
            .environments(cx)
            .iter()
            .map(|e| (VariableScope::ENVIRONMENT, e.id.clone()))
            .collect();
        if let Some(c) = self.collection(picked, cx) {
            wanted.push((VariableScope::COLLECTION, c.id.clone()));
        }
        let ids: HashSet<&str> = wanted.iter().map(|(_, id)| id.as_str()).collect();
        self.variables.retain(|id, _| ids.contains(id.as_str()));
        for (scope, id) in wanted {
            if self.variables.contains_key(&id) {
                continue;
            }
            let args = VariablesScopeArgs {
                scope,
                owner_id: id.clone(),
            };
            let Ok(key) = Key::new(VARIABLES_SERVICE_LIST, &(args,)) else {
                continue;
            };
            let query = Query::new(&key, Keep::WhileOpen, cx);
            self.subscriptions.push(query.observe(cx));
            self.variables.insert(id, query);
        }
    }

    /// Whether the values of `owner_id` have landed.
    pub(crate) fn loaded(&self, owner_id: &str, cx: &App) -> bool {
        self.variables
            .get(owner_id)
            .is_some_and(|q| q.state(cx).data.is_some())
    }

    pub(crate) fn variables<'a>(&'a self, owner_id: &str, cx: &'a App) -> &'a [Variable] {
        self.variables
            .get(owner_id)
            .and_then(|q| q.state(cx).data)
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn matrix(&self, picked: &str, cx: &App) -> Rc<Matrix> {
        if let Some((inputs, matrix)) = self.built.borrow().as_ref()
            && self.unchanged(inputs, picked, cx)
        {
            return matrix.clone();
        }
        let matrix = Rc::new(self.build(picked, cx));
        let inputs = Inputs {
            picked: picked.to_owned(),
            environments: self.environments(cx).to_vec(),
            collection: self.collection(picked, cx).cloned(),
            config: self.config(cx).cloned(),
            access: self.access(cx).cloned(),
            variables: self
                .variables
                .keys()
                .map(|id| (id.clone(), self.variables(id, cx).to_vec()))
                .collect(),
        };
        *self.built.borrow_mut() = Some((inputs, matrix.clone()));
        matrix
    }

    fn access<'a>(&'a self, cx: &'a App) -> Option<&'a Vec<EnvView>> {
        self.access.as_ref().and_then(|q| q.state(cx).data)
    }

    fn unchanged(&self, inputs: &Inputs, picked: &str, cx: &App) -> bool {
        inputs.picked == picked
            && inputs.environments == self.environments(cx)
            && inputs.collection.as_ref() == self.collection(picked, cx)
            && inputs.config.as_ref() == self.config(cx)
            && inputs.access.as_ref() == self.access(cx)
            && inputs.variables.len() == self.variables.len()
            && self.variables.keys().all(|id| {
                inputs
                    .variables
                    .get(id)
                    .is_some_and(|v| v == self.variables(id, cx))
            })
    }

    fn build(&self, picked: &str, cx: &App) -> Matrix {
        let broken: HashSet<&str> = self
            .config(cx)
            .map(|v| {
                v.files
                    .iter()
                    .filter(|f| f.problem.is_some())
                    .map(|f| f.file.as_str())
                    .collect()
            })
            .unwrap_or_default();
        let collection = self.collection(picked, cx).map(|c| Owner {
            scope: VariableScope::COLLECTION,
            id: c.id.clone(),
            name: c.name.clone(),
            file: c.file.clone(),
            color: String::new(),
            is_active: false,
            broken: broken.contains(c.file.as_str()),
        });
        let environments = self.environments(cx).iter().map(|e| Owner {
            scope: VariableScope::ENVIRONMENT,
            id: e.id.clone(),
            name: e.name.clone(),
            file: e.file.clone(),
            color: e.color.clone(),
            is_active: e.is_active,
            broken: broken.contains(e.file.as_str()),
        });
        let shared = self
            .access(cx)
            .map(|envs| {
                envs.iter()
                    .flat_map(|env| {
                        env.variables
                            .iter()
                            .map(|v| (env.id.clone(), v.name.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Matrix::new(
            collection.into_iter().chain(environments).collect(),
            |owner| self.variables(owner, cx),
            shared,
        )
    }
}

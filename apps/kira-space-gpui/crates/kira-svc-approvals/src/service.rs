//! The queue. State, list event and prompt change under one lock, so a fast answer cannot close a
//! prompt before it is open. Lock order: approvals, router, windows.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use kira_base::sync::lock;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError};
use kira_svc_prompts::{Opened, Pending, Router};
use kira_wire::Json;
use kira_wire::approvals::{AnswerArgs, Item, Result as Answered};
use kira_wire::bridge::{APPROVALS_SERVICE_ANSWER, APPROVALS_SERVICE_LIST};
use kira_wire::channels::APPROVALS_CHANGED;
use kira_wire::door_out::{
    DOOR_APPROVALS_PUT, DOOR_APPROVALS_REMOVE, DOOR_PROMPTS_CLOSE, DOOR_PROMPTS_OPEN,
};
use kira_wire::prompts::Kind;

use crate::block::{BLOCK_KINDS, BlockOwner};

/// Answers the items of a kind. A resolved item is not found; the owner removes it from the queue.
pub trait Owner: Send + Sync + 'static {
    /// `options` is what the window sent for this id, null when nothing.
    fn answer(
        &self,
        reference: String,
        approve: bool,
        options: Json,
    ) -> BoxFuture<'static, Result<(), ServiceError>>;
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) items: Pending<Item>,
    owners: HashMap<&'static str, Arc<dyn Owner>>,
    /// Prompts the data program opened, as kind and reference.
    pub(crate) block_prompts: HashSet<(Cow<'static, str>, String)>,
}

pub struct ApprovalsService {
    pub(crate) router: Arc<Router>,
    pub(crate) ctx: OnceLock<Ctx>,
    state: Mutex<State>,
}

impl ApprovalsService {
    pub fn new(router: Arc<Router>) -> Arc<Self> {
        Arc::new_cyclic(|me| {
            let block: Arc<dyn Owner> = Arc::new(BlockOwner::new(me.clone()));
            Self {
                router,
                ctx: OnceLock::new(),
                state: Mutex::new(State {
                    owners: BLOCK_KINDS.map(|kind| (kind, block.clone())).into(),
                    ..State::default()
                }),
            }
        })
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Names who answers the items of `kind`.
    pub fn register_owner(&self, kind: &'static str, owner: Arc<dyn Owner>) {
        self.state().owners.insert(kind, owner);
    }

    fn list_of(state: &State) -> Vec<Item> {
        let mut out = state.items.snapshot();
        out.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        out
    }

    pub fn list(&self) -> Vec<Item> {
        Self::list_of(&self.state())
    }

    fn publish(&self, state: &State) {
        if let Some(ctx) = self.ctx.get() {
            ctx.events().emit(APPROVALS_CHANGED, Self::list_of(state));
        }
    }

    /// Adds `item` or replaces the one with its id. A new id opens its prompt; `title` is the
    /// note's and never goes to a window.
    pub fn put(&self, item: Item, title: String) {
        let mut state = self.state();
        let id = item.id.clone();
        let created_at = (item.created_at != 0).then_some(item.created_at);
        if state.items.add(id.clone(), item).is_none() {
            self.router.open(Opened {
                kind: Kind::APPROVAL,
                reference: id,
                origin: String::new(),
                title,
                created_at,
            });
        }
        self.publish(&state);
    }

    /// Drops the item and closes its prompt. An unknown id is ignored.
    pub fn remove(&self, id: &str) {
        self.take(&mut self.state(), id);
    }

    fn take(&self, state: &mut State, id: &str) {
        if state.items.remove(id).is_none() {
            return;
        }
        self.router.close(&Kind::APPROVAL, id);
        self.publish(state);
    }

    /// Drops what the lost data program asked for: its items and its prompts. An answer still
    /// under way fails as unavailable by itself.
    pub fn program_lost(&self) {
        let mut state = self.state();
        let gone: Vec<String> = state
            .items
            .values()
            .filter(|item| BLOCK_KINDS.contains(&item.kind.as_str()))
            .map(|item| item.id.clone())
            .collect();
        for id in gone {
            self.take(&mut state, &id);
        }
        for (kind, reference) in std::mem::take(&mut state.block_prompts) {
            self.router.close(&Kind(kind), &reference);
        }
    }

    async fn answer_one(&self, id: &str, approve: bool, options: Json) -> Result<(), ServiceError> {
        let found = {
            let state = self.state();
            state.items.get(id).and_then(|item| {
                let owner = state.owners.get(item.kind.as_str())?.clone();
                let reference = id
                    .strip_prefix(item.kind.as_str())
                    .and_then(|rest| rest.strip_prefix(':'))
                    .unwrap_or(id);
                Some((owner, reference.to_owned()))
            })
        };
        let Some((owner, reference)) = found else {
            return Err(ServiceError::not_found_named("approval"));
        };
        owner.answer(reference, approve, options).await
    }

    /// One result per id; a failure does not stop the others.
    async fn answer(&self, mut args: AnswerArgs) -> Result<Vec<Answered>, ServiceError> {
        if args.ids.is_empty() {
            return Err(ServiceError::required("ids"));
        }
        let mut out = Vec::with_capacity(args.ids.len());
        for id in args.ids {
            let options = args.options.remove(&id).unwrap_or_default();
            let (code, error) = match self.answer_one(&id, args.approve, options).await {
                Ok(()) => Default::default(),
                Err(failed) => (failed.code, failed.message),
            };
            out.push(Answered { id, code, error });
        }
        Ok(out)
    }
}

impl Service for ApprovalsService {
    fn name(&self) -> &'static str {
        "approvals"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            APPROVALS_SERVICE_LIST,
            |service: Arc<Self>, _, _| async move { Ok(service.list()) },
        );
        to.method(
            APPROVALS_SERVICE_ANSWER,
            |service: Arc<Self>, _, (args,)| async move { service.answer(args).await },
        );
        to.program_lost(|service: Arc<Self>, _, _| async move { service.program_lost() });
        to.door_channel(
            DOOR_APPROVALS_PUT,
            |service: Arc<Self>, _, approval| async move {
                service.door_put(approval);
                Ok(())
            },
        );
        to.door_channel(
            DOOR_APPROVALS_REMOVE,
            |service: Arc<Self>, _, approval| async move {
                service.door_remove(&approval);
                Ok(())
            },
        );
        to.door_channel(
            DOOR_PROMPTS_OPEN,
            |service: Arc<Self>, _, prompt| async move {
                service.door_open(prompt);
                Ok(())
            },
        );
        to.door_channel(
            DOOR_PROMPTS_CLOSE,
            |service: Arc<Self>, _, prompt| async move {
                service.door_close(prompt);
                Ok(())
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        // A second start keeps the first context.
        self.ctx.set(ctx).ok();
        Box::pin(async { Ok(()) })
    }
}

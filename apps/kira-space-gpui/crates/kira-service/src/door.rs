//! The doors between the Rust services and the Go program. The program's calls come through
//! [`Doors`], its notices as events on channel `Door<Group>.<Method>`, and [`Ctx::door`] calls it.

use std::collections::HashMap;
use std::pin::pin;
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, OnceLock, Weak};

use futures_util::future::BoxFuture;
use kira_backend::message::Event;
use kira_backend::relay::{DATA_LOST, DATA_RESTARTED};
use kira_backend::{CallError, DoorCalls, HostCancel, HostResult, guard_future};
use kira_wire::{Json, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::ctx::{Ctx, Shared};
use crate::error::{ServiceError, codes};

/// Takes a door message's one object.
type Handler<R> =
    Arc<dyn Fn(Ctx, Json) -> BoxFuture<'static, Result<R, ServiceError>> + Send + Sync>;

/// How the data program was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    /// Another one runs in its place.
    Restarted,
    /// There will be no other.
    GaveUp,
}

/// What the notices lane carries, in the order the program's events came.
pub(crate) enum Notice {
    Door(Event),
    Lost(Loss),
}

type Lost = Arc<dyn Fn(Ctx, Loss) -> BoxFuture<'static, ()> + Send + Sync>;

/// What the services take of the Go program.
#[derive(Default)]
pub(crate) struct DoorTable {
    calls: HashMap<&'static str, Handler<Json>>,
    notices: HashMap<&'static str, Vec<Handler<()>>>,
    lost: Vec<(&'static str, Lost)>,
}

impl DoorTable {
    /// `false` when the call already has its answerer.
    pub(crate) fn call<A, R, F, Fut>(&mut self, method: Method<A, R>, handler: F) -> bool
    where
        A: DeserializeOwned + Send + 'static,
        R: Serialize + Send + 'static,
        F: Fn(Ctx, A) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<R, ServiceError>> + Send + 'static,
    {
        let name = method.name();
        let handler = Arc::new(handler);
        let erased: Handler<Json> = Arc::new(move |ctx, args| {
            let handler = handler.clone();
            Box::pin(async move {
                let args = decode(name, args)?;
                Ok(serde_json::to_value(handler(ctx, args).await?)?)
            })
        });
        self.calls.insert(name, erased).is_none()
    }

    /// Takers of one notice hear it in the order they were added.
    pub(crate) fn notice<A, F, Fut>(&mut self, channel: Method<A, ()>, handler: F)
    where
        A: DeserializeOwned + Send + 'static,
        F: Fn(Ctx, A) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), ServiceError>> + Send + 'static,
    {
        let name = channel.name();
        let handler = Arc::new(handler);
        let erased: Handler<()> = Arc::new(move |ctx, args| {
            let handler = handler.clone();
            Box::pin(async move {
                let args = decode(name, args)?;
                handler(ctx, args).await
            })
        });
        self.notices.entry(name).or_default().push(erased);
    }

    /// Takers hear of a loss in the order they were added.
    pub(crate) fn lost<F, Fut>(&mut self, service: &'static str, handler: F)
    where
        F: Fn(Ctx, Loss) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let erased: Lost = Arc::new(move |ctx, loss| Box::pin(handler(ctx, loss)));
        self.lost.push((service, erased));
    }
}

fn decode<A: DeserializeOwned>(method: &str, args: Json) -> Result<A, ServiceError> {
    kira_wire::decode(args)
        .map_err(|error| ServiceError::new(codes::BAD_REQUEST, format!("{method}: {error}")))
}

/// What a door message is answered from, once the backend is made.
pub(crate) struct Answering {
    pub(crate) shared: Arc<Shared>,
    pub(crate) table: DoorTable,
    /// Cancelled once the backend has stopped.
    pub(crate) token: CancellationToken,
}

impl Answering {
    fn ctx(&self) -> Ctx {
        Ctx {
            shared: self.shared.clone(),
            token: self.token.child_token(),
        }
    }

    fn call(&self, method: &str, args: Json, cancel: &HostCancel) -> Result<Json, ServiceError> {
        let Some((&name, handler)) = self.table.calls.get_key_value(method) else {
            return Err(ServiceError::new(
                codes::UNKNOWN_METHOD,
                format!("unknown host call {method}"),
            ));
        };
        let (done, answer) = sync_channel(1);
        let ctx = self.ctx();
        let (token, cancel) = (ctx.token.clone(), cancel.clone());
        let work = handler(ctx, args);
        self.shared.spawner.detached(async move {
            let mut work = pin!(guard_future(name, work));
            let result = tokio::select! {
                result = &mut work => result,
                // Not dropped: it ends what it started and answers with what it got.
                () = cancel.cancelled() => {
                    token.cancel();
                    work.await
                }
            };
            // The caller may have stopped waiting.
            done.send(result).ok();
        });
        match answer.recv() {
            Ok(Ok(result)) => result,
            Ok(Err(panic)) => Err(ServiceError::from_wire(panic)),
            // Only a backend that ends drops the work.
            Err(_) => Err(ended(method)),
        }
    }

    /// Settles what the lost program left, then tells the app. No notice of a new program is taken
    /// before this ends.
    async fn lose(&self, loss: Loss) {
        for (service, taker) in &self.table.lost {
            let work = taker(self.ctx(), loss);
            let settled = guard_future(format!("{service}.program_lost"), async move {
                work.await;
            })
            .await;
            if settled.is_err() {
                tracing::error!(scope = "door", service, "program loss not handled");
            }
        }
        let channel = match loss {
            Loss::Restarted => DATA_RESTARTED,
            Loss::GaveUp => DATA_LOST,
        };
        self.ctx().events().emit(channel, ());
    }

    /// Hands the notices to their takers one at a time, as they came. A program that ends while
    /// `stopping` is cancelled was told to.
    pub(crate) async fn hear(
        &self,
        mut notices: mpsc::UnboundedReceiver<Notice>,
        stopping: &CancellationToken,
    ) {
        while let Some(notice) = notices.recv().await {
            let event = match notice {
                Notice::Door(event) => event,
                Notice::Lost(loss) => {
                    if !stopping.is_cancelled() {
                        self.lose(loss).await;
                    }
                    continue;
                }
            };
            let channel = event.channel.as_str();
            let Some((&name, takers)) = self.table.notices.get_key_value(channel) else {
                tracing::debug!(scope = "door", channel, "no service takes this notice");
                continue;
            };
            for taker in takers {
                let work = taker(self.ctx(), event.payload.clone());
                let failed = match guard_future(name, work).await {
                    Ok(Ok(())) => continue,
                    Ok(Err(error)) => error.into_wire(),
                    Err(panic) => panic,
                };
                // The text may quote the payload, which may hold values.
                tracing::warn!(
                    scope = "door",
                    channel,
                    code = failed.code,
                    "notice not handled"
                );
            }
        }
    }
}

fn ended(method: &str) -> ServiceError {
    ServiceError::new(codes::UNAVAILABLE, format!("{method}: the backend ended"))
}

/// The answerer of the Go program's door calls. Made before that program, which takes it in its
/// start options, and bound by the backend in [`crate::Config::doors`]. Clones are one.
#[derive(Clone, Default)]
pub struct Doors(Arc<OnceLock<Weak<Answering>>>);

impl Doors {
    pub(crate) fn bind(&self, answering: &Arc<Answering>) {
        // One backend per program: a second bind keeps the first.
        self.0.set(Arc::downgrade(answering)).ok();
    }
}

impl DoorCalls for Doors {
    /// Waits for the backend to be made, never for its services: the Go program asks while its
    /// own start is pending.
    fn answer(&self, method: &str, args: Json, cancel: &HostCancel) -> HostResult<Json> {
        let answered = match self.0.wait().upgrade() {
            Some(answering) => answering.call(method, args, cancel),
            None => Err(ended(method)),
        };
        answered.map_err(ServiceError::into_wire)
    }
}

impl Ctx {
    /// Calls the Go program. Without one, or with a lost one, the answer is `E_UNAVAILABLE`.
    pub async fn door<A: Serialize, R: DeserializeOwned + 'static>(
        &self,
        method: Method<A, R>,
        args: A,
    ) -> Result<R, ServiceError> {
        let name = method.name();
        let unavailable =
            |why: &str| ServiceError::new(codes::UNAVAILABLE, format!("{name}: {why}"));
        let Some(program) = &self.shared.program else {
            return Err(unavailable("there is no data program"));
        };
        // A bound method: its one argument in a list.
        let args = [serde_json::to_value(args)?];
        let call = program.call(Method::<[Json; 1], R>::new(name), args);
        tokio::select! {
            answer = call.wait() => answer.map_err(|error| match error {
                CallError::Remote(error) => ServiceError::from_wire(error),
                CallError::BackendGone(_) => unavailable("the data program is gone"),
                other => ServiceError::new(codes::INTERNAL, format!("{name}: {other}")),
            }),
            // Dropping the wait cancels the program's call.
            () = self.token.cancelled() => Err(ServiceError::new(
                codes::CANCELLED,
                format!("{name}: cancelled"),
            )),
        }
    }
}

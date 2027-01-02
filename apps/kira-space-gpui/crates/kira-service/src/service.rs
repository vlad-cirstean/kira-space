//! A service and the table of what it serves.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use kira_backend::is_door_call;
use kira_backend::message::StreamName;
use kira_wire::{Json, Method};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::args::Args;
use crate::ctx::Ctx;
use crate::door::{DoorTable, Loss};
use crate::error::ServiceError;
use crate::shell::Shell;
use crate::stream::ServerStream;

pub trait Service: Any + Send + Sync + 'static {
    fn name(&self) -> &'static str;

    fn register(self: Arc<Self>, to: &mut Registry);

    /// Services start one after another, in the order they were given. Calls wait for all of them.
    /// One whose `start` fails or is abandoned by a stop gets no `stop`: its context is cancelled,
    /// which ends its tasks.
    fn start(self: Arc<Self>, _: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async { Ok(()) })
    }

    /// Services stop newest first.
    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
}

/// Takes the decoded argument array and gives the result's JSON text.
pub(crate) type MethodHandler =
    Arc<dyn Fn(Ctx, Vec<Json>) -> BoxFuture<'static, Result<Vec<u8>, ServiceError>> + Send + Sync>;

pub(crate) type StreamHandler =
    Arc<dyn Fn(Ctx, ServerStream) -> BoxFuture<'static, Result<(), ServiceError>> + Send + Sync>;

/// Why a backend could not be put together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildError {
    Twice(String),
    /// The name belongs to a data service, which the Go program serves.
    DataService(String),
    /// Door methods are the Go program's to call, never the app's; and only a door is taken as
    /// one.
    Door(String),
    TwoShells,
    /// A handler of another service than the one registering.
    Foreign(String),
    Runtime(String),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Twice(name) => write!(f, "{name} is registered twice"),
            Self::DataService(name) => write!(f, "{name} belongs to a data service"),
            Self::Door(name) => write!(f, "{name} is a door method, or is none"),
            Self::TwoShells => f.write_str("two services provide the shell"),
            Self::Foreign(name) => write!(f, "{name} is registered by another service"),
            Self::Runtime(why) => write!(f, "start the backend runtime: {why}"),
        }
    }
}

impl std::error::Error for BuildError {}

/// Whether the app may never call `method`.
pub(crate) fn is_door(method: &str) -> bool {
    // And `<Service>.Door<Name>`.
    is_door_call(method)
        || method
            .split_once('.')
            .is_some_and(|(_, name)| name.starts_with("Door"))
}

/// What the services serve.
pub struct Registry {
    /// The service that is registering.
    current: Option<Arc<dyn Service>>,
    data: &'static [&'static str],
    pub(crate) methods: HashMap<&'static str, MethodHandler>,
    pub(crate) streams: Vec<(StreamName, StreamHandler)>,
    pub(crate) doors: DoorTable,
    pub(crate) shell: Option<Arc<dyn Shell>>,
    pub(crate) error: Option<BuildError>,
}

impl Registry {
    pub(crate) fn new(data: &'static [&'static str]) -> Self {
        Self {
            current: None,
            data,
            methods: HashMap::new(),
            streams: Vec::new(),
            doors: DoorTable::default(),
            shell: None,
            error: None,
        }
    }

    pub(crate) fn add(&mut self, service: Arc<dyn Service>) {
        self.current = Some(service.clone());
        service.register(self);
        self.current = None;
    }

    fn fail(&mut self, error: BuildError) {
        self.error.get_or_insert(error);
    }

    fn current<S: Service>(&self) -> Option<Arc<S>> {
        let current: Arc<dyn Any + Send + Sync> = self.current.clone()?;
        current.downcast().ok()
    }

    /// Serves `method` with `handler`, which takes the service that is registering.
    pub fn method<S, A, R, F, Fut>(&mut self, method: Method<A, R>, handler: F)
    where
        S: Service,
        A: Args + Send + 'static,
        R: Serialize + Send + 'static,
        F: Fn(Arc<S>, Ctx, A) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<R, ServiceError>> + Send + 'static,
    {
        let name = method.name();
        if is_door(name) {
            return self.fail(BuildError::Door(name.into()));
        }
        let service = name.split_once('.').map_or(name, |(service, _)| service);
        if self.data.contains(&service) {
            return self.fail(BuildError::DataService(name.into()));
        }
        let Some(service) = self.current::<S>() else {
            return self.fail(BuildError::Foreign(name.into()));
        };
        let handler = Arc::new(handler);
        let erased: MethodHandler = Arc::new(move |ctx, args| {
            let (handler, service) = (handler.clone(), service.clone());
            Box::pin(async move {
                let args = A::decode(name, args)?;
                let result = handler(service, ctx, args).await?;
                Ok(serde_json::to_vec(&result)?)
            })
        });
        if self.methods.insert(name, erased).is_some() {
            self.fail(BuildError::Twice(name.into()));
        }
    }

    /// Serves the streams of `name` the app opens.
    pub fn stream<S, F, Fut>(&mut self, name: StreamName, handler: F)
    where
        S: Service,
        F: Fn(Arc<S>, Ctx, ServerStream) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), ServiceError>> + Send + 'static,
    {
        let Some(service) = self.current::<S>() else {
            return self.fail(BuildError::Foreign(format!("{name:?} stream")));
        };
        let erased: StreamHandler =
            Arc::new(move |ctx, stream| Box::pin(handler(service.clone(), ctx, stream)));
        if self.streams.iter().any(|(served, _)| *served == name) {
            return self.fail(BuildError::Twice(format!("{name:?} stream")));
        }
        self.streams.push((name, erased));
    }

    /// Answers the Go program's door call `method`. The app cannot call it. A handler captures
    /// nothing: its state is the service.
    pub fn door<S, A, R, Fut>(&mut self, method: Method<A, R>, handler: fn(Arc<S>, Ctx, A) -> Fut)
    where
        S: Service,
        A: DeserializeOwned + Send + 'static,
        R: Serialize + Send + 'static,
        Fut: Future<Output = Result<R, ServiceError>> + Send + 'static,
    {
        let name = method.name();
        let Some(service) = self.door_taker::<S>(name) else {
            return;
        };
        let added = self
            .doors
            .call(method, move |ctx, args| handler(service.clone(), ctx, args));
        if !added {
            self.fail(BuildError::Twice(name.into()));
        }
    }

    /// Takes the Go program's notice `channel`. Notices are handled one at a time in the order
    /// sent; none reaches a window.
    pub fn door_channel<S, A, Fut>(
        &mut self,
        channel: Method<A, ()>,
        handler: fn(Arc<S>, Ctx, A) -> Fut,
    ) where
        S: Service,
        A: DeserializeOwned + Send + 'static,
        Fut: Future<Output = Result<(), ServiceError>> + Send + 'static,
    {
        let Some(service) = self.door_taker::<S>(channel.name()) else {
            return;
        };
        self.doors.notice(channel, move |ctx, args| {
            handler(service.clone(), ctx, args)
        });
    }

    /// Tells the service the Go program was lost, so that it settles what that program left. It
    /// runs in order with the program's notices, before any of a new program.
    pub fn program_lost<S, Fut>(&mut self, handler: fn(Arc<S>, Ctx, Loss) -> Fut)
    where
        S: Service,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let Some(service) = self.current::<S>() else {
            return self.fail(BuildError::Foreign("program_lost".into()));
        };
        self.doors.lost(service.name(), move |ctx, loss| {
            handler(service.clone(), ctx, loss)
        });
    }

    fn door_taker<S: Service>(&mut self, name: &str) -> Option<Arc<S>> {
        if !is_door_call(name) {
            self.fail(BuildError::Door(name.into()));
            return None;
        }
        let service = self.current::<S>();
        if service.is_none() {
            self.fail(BuildError::Foreign(name.into()));
        }
        service
    }

    /// Makes `shell` the one that hears about windows and quit.
    pub fn shell(&mut self, shell: Arc<dyn Shell>) {
        if self.shell.replace(shell).is_some() {
            self.fail(BuildError::TwoShells);
        }
    }
}

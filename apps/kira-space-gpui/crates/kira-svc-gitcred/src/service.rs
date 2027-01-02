//! `GitCredentialService`, and the broker it holds for the backend's life.

use std::sync::{Arc, OnceLock};

use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError};
use kira_wire::bridge::{GIT_CREDENTIAL_SERVICE_PENDING, GIT_CREDENTIAL_SERVICE_PROVIDE};
use zeroize::Zeroizing;

use crate::broker::{Broker, Options};
use crate::relay::Relay;

pub struct GitCredentialService {
    relay: Arc<Relay>,
    broker: OnceLock<Arc<Broker>>,
}

impl GitCredentialService {
    pub fn new(relay: Arc<Relay>) -> Arc<Self> {
        Arc::new(Self {
            relay,
            broker: OnceLock::new(),
        })
    }

    pub fn relay(&self) -> &Arc<Relay> {
        &self.relay
    }

    /// None before the service started, and when no broker could start: remote operations then
    /// run without askpass.
    pub fn broker(&self) -> Option<&Arc<Broker>> {
        self.broker.get()
    }
}

impl Service for GitCredentialService {
    fn name(&self) -> &'static str {
        "git credentials"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            GIT_CREDENTIAL_SERVICE_PENDING,
            |service: Arc<Self>, _, _| async move { Ok(service.relay.list()) },
        );
        to.method(
            GIT_CREDENTIAL_SERVICE_PROVIDE,
            |service: Arc<Self>, _, (args,)| async move {
                if args.request_id.is_empty() {
                    return Err(ServiceError::required("requestId"));
                }
                let secret = args.secret.map(Zeroizing::new);
                Ok(service.relay.provide(&args.request_id, secret))
            },
        );
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        self.relay.start(ctx.events());
        match Broker::bind(Options::default()) {
            Ok((broker, server)) => {
                self.broker.set(broker).ok();
                let (_, stop) = ctx.cancellable();
                ctx.spawn_essential("git askpass", async move {
                    server
                        .serve(stop)
                        .await
                        .map_err(|error| ServiceError::contract("git askpass").with_cause(error))
                });
            }
            Err(error) => tracing::warn!(
                scope = "startup",
                error = %error,
                "git askpass unavailable; remote operations run without it"
            ),
        }
        Box::pin(async { Ok(()) })
    }
}

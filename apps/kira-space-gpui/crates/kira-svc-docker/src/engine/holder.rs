//! The one engine every reader and stream shares: the chosen context, the client made on first use,
//! and the engine's status.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_service::{Ctx, ServiceError, codes};
use kira_wire::docker::{ContextInfo, Endpoint, EngineInfo, Status};
use serde::Deserialize;

use super::cli_context::CliContext;
use super::client::Client;
use super::endpoint::{Env, Resolved, list_contexts, resolve};
use super::error::EngineError;
use crate::raw;

/// Ping and info together.
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Default)]
struct State {
    selected: String,
    client: Option<Arc<Client>>,
    /// Counts resets, so that a client built before one is not kept.
    generation: u64,
}

pub struct Engine {
    ctx: Ctx,
    env: Env,
    cli: CliContext,
    state: Mutex<State>,
}

/// `GET /info`, read raw: the library's type has enums a newer engine can outgrow.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Info {
    server_version: String,
    #[serde(rename = "OSType")]
    os_type: String,
    architecture: String,
    operating_system: String,
    kernel_version: String,
    #[serde(rename = "NCPU")]
    ncpu: i64,
    mem_total: i64,
    containers: i64,
    containers_running: i64,
    containers_paused: i64,
    containers_stopped: i64,
    images: i64,
}

impl Engine {
    /// `ctx` is the service's own: connections outlive the calls that make them.
    pub fn new(ctx: Ctx, env: Env) -> Self {
        Self {
            ctx,
            env,
            cli: CliContext::default(),
            state: Mutex::default(),
        }
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    pub fn selected(&self) -> String {
        lock(&self.state).selected.clone()
    }

    /// Every docker context, the chosen or current one marked.
    pub async fn contexts(&self) -> Result<Vec<ContextInfo>, ServiceError> {
        let selected = self.selected();
        list_contexts(&self.env, &selected, &self.cli)
            .await
            .map_err(|error| ServiceError::new(codes::INTERNAL, error.to_string()))
    }

    /// Refuses a context that cannot be used, before it is chosen.
    pub async fn check(&self, name: &str) -> Result<(), ServiceError> {
        resolve(&self.env, name, &self.cli)
            .await
            .map(drop)
            .map_err(|error| ServiceError::new(codes::BAD_REQUEST, error.to_string()))
    }

    /// The client, connected on first use. No lock is held while it connects.
    pub async fn client(&self) -> Result<Arc<Client>, EngineError> {
        self.connected().await.map_err(|failed| failed.1)
    }

    /// [`Self::client`] for a method, whose failure is the wire's.
    pub async fn for_call(&self) -> Result<Arc<Client>, ServiceError> {
        let connected = self.connected().await;
        connected.map_err(|failed| {
            let (endpoint, error) = *failed;
            error.into_service(&endpoint, &self.env)
        })
    }

    /// The wire's error for `error` from a call over `client`.
    pub fn failed(&self, client: &Client, error: EngineError) -> ServiceError {
        error.into_service(client.endpoint(), &self.env)
    }

    /// The endpoint comes with a failure, for the status to show.
    async fn connected(&self) -> Result<Arc<Client>, Box<(Endpoint, EngineError)>> {
        let (selected, generation) = {
            let state = lock(&self.state);
            if let Some(client) = &state.client {
                return Ok(client.clone());
            }
            (state.selected.clone(), state.generation)
        };
        let resolved = resolve(&self.env, &selected, &self.cli)
            .await
            .map_err(|error| Box::new((Endpoint::default(), error)))?;
        let endpoint = resolved.endpoint.clone();
        let client = Client::connect(&self.ctx, &self.env, resolved)
            .await
            .map_err(|error| Box::new((endpoint, error)))?;
        let client = Arc::new(client);
        let mut state = lock(&self.state);
        if state.generation != generation {
            return Ok(client);
        }
        Ok(state.client.get_or_insert(client).clone())
    }

    fn forget(&self, state: &mut State) {
        state.client = None;
        state.generation += 1;
        self.cli.forget();
    }

    /// Drops the client and the CLI's context, so that a changed environment is seen.
    pub fn reset(&self) {
        self.forget(&mut lock(&self.state));
    }

    /// Chooses the context, "" for automatic.
    pub fn select(&self, name: &str) {
        let mut state = lock(&self.state);
        name.clone_into(&mut state.selected);
        self.forget(&mut state);
    }

    /// Drops a client of the default or a probed socket, so that the next call looks again.
    pub fn drop_fallback(&self) -> bool {
        let mut state = lock(&self.state);
        let fallback = state
            .client
            .as_ref()
            .is_some_and(|client| matches!(&*client.endpoint().source, "default" | "probe"));
        if fallback {
            self.forget(&mut state);
        }
        fallback
    }

    async fn resolved(&self) -> Result<Resolved, EngineError> {
        let selected = self.selected();
        resolve(&self.env, &selected, &self.cli).await
    }

    /// Whether the engine is reached over `tcp` or `ssh`, without connecting to it.
    pub async fn remote(&self) -> bool {
        let current = lock(&self.state).client.clone();
        match current {
            Some(client) => client.endpoint().remote,
            None => self
                .resolved()
                .await
                .is_ok_and(|found| found.endpoint.remote),
        }
    }

    fn unavailable(&self, mut endpoint: Endpoint, error: &EngineError) -> Status {
        if endpoint.host.is_empty() {
            endpoint.host = self.env.var("DOCKER_HOST").unwrap_or_default();
        }
        Status {
            state: "unavailable".to_owned(),
            reason: error.reason(&endpoint, &self.env).to_owned(),
            message: error.to_string(),
            endpoint,
            engine: None,
        }
    }

    /// Pings the engine; `refresh` drops the client first.
    pub async fn status(&self, refresh: bool) -> Status {
        if refresh {
            self.reset();
        }
        let asked = tokio::time::timeout(STATUS_TIMEOUT, async {
            let client = self.connected().await?;
            let endpoint = client.endpoint().clone();
            match info_of(&client).await {
                Ok(engine) => Ok((endpoint, engine)),
                Err(error) => Err(Box::new((endpoint, error))),
            }
        });
        match asked.await {
            Ok(Ok((endpoint, engine))) => Status {
                state: "ok".to_owned(),
                endpoint,
                engine: Some(engine),
                ..Status::default()
            },
            Ok(Err(failed)) => {
                let (endpoint, error) = *failed;
                self.unavailable(endpoint, &error)
            }
            Err(_) => {
                let endpoint = self
                    .resolved()
                    .await
                    .map_or_else(|_| Endpoint::default(), |found| found.endpoint);
                self.unavailable(endpoint, &EngineError::Timeout)
            }
        }
    }
}

async fn info_of(client: &Client) -> Result<EngineInfo, EngineError> {
    let api_version = client.ping().await?;
    let info: Info = raw::whole(client.get_json("/info").await?)?;
    Ok(EngineInfo {
        version: info.server_version,
        api_version,
        os: info.os_type,
        arch: info.architecture,
        operating_system: info.operating_system,
        kernel_version: info.kernel_version,
        cpus: info.ncpu,
        mem_total: info.mem_total,
        containers: info.containers,
        running: info.containers_running,
        paused: info.containers_paused,
        stopped: info.containers_stopped,
        images: info.images,
    })
}

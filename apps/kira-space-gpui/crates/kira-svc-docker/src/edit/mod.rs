//! The editor of one container: what it shows, what it accepts, and the two ways to apply it.

mod build;
mod in_place;
mod recreate;
mod spec;
mod validate;

use std::time::Duration;

use hyper::Method;
use kira_base::clock::deadline;
use kira_messages::messages::catalog::backend::{
    CORE_DOCKER_EDIT_CHANGED_SINCE_LOAD_BODY, CORE_DOCKER_EDIT_EDIT_IN_PROGRESS_BODY,
};
use kira_messages::text::backend::CoreDockerEditManagedBody;
use kira_service::{ServiceError, codes};
use kira_wire::docker::EditSpec;
use serde_json::Value;
use tokio::time::{Instant, timeout_at};

use crate::actions::{Claim, Claims};
use crate::engine::{Client, EngineError, Env, escape};
use crate::raw::{self, Inspect};

pub use build::{Built, ImageDefaults, build};
pub use in_place::{resource_delta, update};
pub use recreate::recreate;
pub use spec::{dependents_of, spec_from_inspect};
pub use validate::{validate_in_place, validate_recreate};

/// The engine calls of one step of work, all under one deadline.
#[derive(Clone, Copy)]
struct Calls<'a> {
    client: &'a Client,
    until: Instant,
}

impl<'a> Calls<'a> {
    fn within(client: &'a Client, limit: Duration) -> Self {
        Self {
            client,
            until: deadline(limit),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Vec<u8>, EngineError> {
        let answer = self.client.raw(method, path, body);
        let bytes = timeout_at(self.until, answer)
            .await
            .map_err(|_| EngineError::Timeout)??;
        Ok(bytes.into())
    }

    async fn post(&self, path: &str, body: Option<&Value>) -> Result<Value, EngineError> {
        let bytes = self.call(Method::POST, path, body).await?;
        Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> Result<Value, EngineError> {
        let bytes = self.call(Method::GET, path, None).await?;
        serde_json::from_slice(&bytes).map_err(EngineError::transport)
    }
}

fn claim<'a>(claims: &'a Claims, id: &str) -> Result<Claim<'a>, ServiceError> {
    claims.claim(id).ok_or_else(|| {
        ServiceError::text(
            codes::CONFLICT,
            CORE_DOCKER_EDIT_EDIT_IN_PROGRESS_BODY.text(),
        )
    })
}

/// The container as it is now, refused when it changed since the editor read it.
async fn load(
    calls: Calls<'_>,
    id: &str,
    base_hash: &str,
) -> Result<(Value, EditSpec), EngineError> {
    let path = format!("/containers/{}/json", escape(id, false)?);
    let raw = calls.get(&path).await?;
    let inspect: Inspect = raw::read(raw.clone()).unwrap_or_default();
    let current = spec_from_inspect(&inspect);
    if current.base_hash != base_hash {
        let text = CORE_DOCKER_EDIT_CHANGED_SINCE_LOAD_BODY.text();
        return Err(ServiceError::text(codes::CONFLICT, text).into());
    }
    if !current.managed.is_empty() {
        let text = CoreDockerEditManagedBody {
            managed: &current.managed,
        };
        return Err(ServiceError::text(codes::BAD_REQUEST, text).into());
    }
    Ok((raw, current))
}

/// The failure of one named step, with what the caller needs to know of the rest.
fn step_error(
    calls: Calls<'_>,
    env: &Env,
    step: &str,
    error: EngineError,
    mut details: serde_json::Map<String, Value>,
) -> ServiceError {
    let mapped = error.into_service(calls.client.endpoint(), env);
    details.insert("step".to_owned(), Value::from(step));
    ServiceError::new(mapped.code, format!("{step}: {}", mapped.message))
        .with_details(Value::Object(details))
}

/// The editable view, with the containers that share this one's network.
pub async fn edit_spec(client: &Client, id: &str) -> Result<EditSpec, EngineError> {
    let calls = Calls::within(client, Duration::from_secs(15));
    let path = format!("/containers/{}/json", escape(id, false)?);
    let inspect: Inspect = raw::read(calls.get(&path).await?).unwrap_or_default();
    let mut spec = spec_from_inspect(&inspect);
    let rows = raw::rows(calls.get("/containers/json?all=1").await?);
    spec.dependents = dependents_of(&inspect.id, &spec.in_place.name, &rows);
    Ok(spec)
}

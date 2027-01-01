//! Start, stop and restart.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use hyper::Method;
use kira_base::sync::unpoisoned;
use kira_messages::messages::catalog::backend::CORE_DOCKER_RESTART_IN_PROGRESS_BODY;
use kira_service::{ServiceError, codes};

use crate::engine::{Client, EngineError, escape};

pub const ACTION_TIMEOUT: Duration = Duration::from_secs(60);

/// The container ids something is being done to, one at a time each.
#[derive(Default)]
pub struct Claims(Mutex<HashSet<String>>);

/// Gives its id back on drop.
pub struct Claim<'a> {
    claims: &'a Claims,
    id: String,
}

impl Claims {
    /// `None` while another holds `id`.
    pub fn claim(&self, id: &str) -> Option<Claim<'_>> {
        unpoisoned(self.0.lock())
            .insert(id.to_owned())
            .then(|| Claim {
                claims: self,
                id: id.to_owned(),
            })
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        unpoisoned(self.claims.0.lock()).remove(&self.id);
    }
}

async fn act(client: &Client, id: &str, verb: &str) -> Result<(), EngineError> {
    let path = format!("/containers/{}/{verb}", escape(id, false)?);
    tokio::time::timeout(ACTION_TIMEOUT, client.raw(Method::POST, &path, None))
        .await
        .map_err(|_| EngineError::Timeout)??;
    Ok(())
}

pub async fn start(client: &Client, id: &str) -> Result<(), EngineError> {
    act(client, id, "start").await
}

pub async fn stop(client: &Client, id: &str) -> Result<(), EngineError> {
    act(client, id, "stop").await
}

/// A second restart of the same container is refused while the first runs.
pub async fn restart(client: &Client, claims: &Claims, id: &str) -> Result<(), EngineError> {
    let Some(_claim) = claims.claim(id) else {
        let text = CORE_DOCKER_RESTART_IN_PROGRESS_BODY.text();
        return Err(ServiceError::text(codes::CONFLICT, text).into());
    };
    act(client, id, "restart").await
}

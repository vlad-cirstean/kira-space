//! What a test sets of the Docker service.

use std::sync::Arc;
use std::time::Duration;

use kira_assembly::{BootProbe, DockerOptions, DockerTiming, bridge_probe};
use kira_service::{ServiceError, codes};
use kira_wire::Json;
use serde::{Deserialize, Serialize};

use crate::late_host::LateHost;
use crate::options::Docker;

/// The client's answer stands for the engine's boot marker.
const BOOT_PROBE: &str = "test.docker.bootProbe";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Boot {
    id: String,
    at_ms: i64,
}

fn millis(value: i64) -> Duration {
    Duration::from_millis(value.try_into().unwrap_or_default())
}

pub(crate) fn options(given: &Docker, host: &LateHost) -> DockerOptions {
    let mut options = DockerOptions::default();
    if let Some(restore) = &given.restore {
        options.timing = DockerTiming {
            tick: millis(restore.tick_ms),
            grace: millis(restore.grace_ms),
            policy_wait: millis(restore.policy_wait_ms),
        };
    }
    if given.boot_probe == "host" {
        options.boot_probe = asked(host.clone());
    }
    options
}

/// The real marker, read by the client, which answers what the app is to see.
fn asked(host: LateHost) -> BootProbe {
    let real = bridge_probe();
    Arc::new(move |ctx, client| {
        let (host, real) = (host.clone(), real.clone());
        Box::pin(async move {
            let (id, at_ms) = real(ctx.clone(), client).await?;
            let boot = Boot { id, at_ms };
            // The host waits for serving to begin, and for the answer.
            let answer = ctx.blocking(move || {
                let args: Json = serde_json::to_value(boot).map_err(|e| e.to_string())?;
                let seen = host.get().call_raw(BOOT_PROBE, args);
                let seen = seen.map_err(|error| error.message)?;
                serde_json::from_value::<Boot>(seen).map_err(|e| e.to_string())
            });
            let seen = answer
                .await?
                .map_err(|why| ServiceError::new(codes::INTERNAL, why))?;
            Ok((seen.id, seen.at_ms))
        })
    })
}

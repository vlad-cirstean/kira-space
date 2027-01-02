//! What a test sets of the system: the keep-awake hold and the consent sheet, both answered by the
//! client.

use std::io;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use kira_assembly::{Answer, Driver, Lost, MakeDriver, OsAuth};
use kira_wire::Json;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::late_host::LateHost;

const ACQUIRE: &str = "test.keepAwake.acquire";
const RELEASE: &str = "test.keepAwake.release";
const AVAILABLE: &str = "test.osAuth.available";
const EVALUATE: &str = "test.osAuth.evaluate";

/// Blocks until the client answered.
fn ask<T: DeserializeOwned>(host: &LateHost, method: &str, args: Json) -> Result<T, String> {
    let answer = host.get().call_raw(method, args);
    serde_json::from_value(answer.map_err(|error| error.message)?).map_err(|e| e.to_string())
}

pub(crate) fn keep_awake(host: &LateHost) -> MakeDriver {
    let host = host.clone();
    Arc::new(move |_| Box::new(HostDriver(host.clone())))
}

struct HostDriver(LateHost);

impl Driver for HostDriver {
    fn acquire(&mut self, _: Lost) -> BoxFuture<'_, io::Result<()>> {
        let taken = ask::<Json>(&self.0, ACQUIRE, json!({}));
        Box::pin(async move { taken.map(drop).map_err(io::Error::other) })
    }

    fn release(&mut self) {
        // Waited for, so that the next take cannot overtake it.
        if let Err(error) = ask::<Json>(&self.0, RELEASE, json!({})) {
            tracing::warn!(scope = "keepawake", error = %error, "release not answered");
        }
    }

    fn supported(&self) -> bool {
        true
    }
}

pub(crate) struct HostAuth(pub(crate) LateHost);

impl OsAuth for HostAuth {
    fn available(&self) -> bool {
        #[derive(Deserialize)]
        struct Available {
            available: bool,
        }
        ask::<Available>(&self.0, AVAILABLE, json!({})).is_ok_and(|said| said.available)
    }

    fn evaluate(&self, reason: &str) -> Answer {
        #[derive(Deserialize)]
        struct Evaluated {
            outcome: u8,
        }
        // The client's numbers: granted, cancelled, unavailable.
        match ask::<Evaluated>(&self.0, EVALUATE, json!({ "reason": reason })) {
            Ok(Evaluated { outcome: 0 }) => Answer::Granted,
            Ok(Evaluated { outcome: 1 }) => Answer::Cancelled,
            Ok(Evaluated { .. }) | Err(_) => Answer::Unavailable,
        }
    }
}

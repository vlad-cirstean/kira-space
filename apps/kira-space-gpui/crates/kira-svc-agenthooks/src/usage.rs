//! The account's five hour and weekly rate limits, as sessions report them: the newest reading
//! wins and numbers alone are kept.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_files::{Perm, Service, WriteOptions};
use kira_svc_agents::headless::{RateLimits, RateWindow};
use kira_wire::agentusage::{Snapshot, Window};
use serde::{Deserialize, Serialize};

use crate::delivery::Usage;

pub const STATE_OK: &str = "ok";
pub const STATE_WAITING: &str = "waiting";
pub const STATE_OFF: &str = "off";

const NOTICE_INTERVAL: Duration = Duration::from_secs(10);

pub struct Options {
    /// Whether the usage setting is on, asked on every call.
    pub enabled: Box<dyn Fn() -> bool + Send + Sync>,
    /// Where the reading is kept for the next start.
    pub path: PathBuf,
    pub clock: Arc<dyn Clock>,
    /// Called after a changed reading, at most once per ten seconds.
    pub changed: Box<dyn Fn() + Send + Sync>,
}

/// The reading, as the file holds it.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Reading {
    five_hour: Option<Window>,
    seven_day: Option<Window>,
    updated_at: i64,
}

#[derive(Default)]
struct State {
    reading: Reading,
    noticed: Option<Instant>,
}

pub struct AgentUsage {
    options: Options,
    state: Mutex<State>,
}

/// Takes `new` into `held` unless it is stale: an earlier reset is an old replay, and of an equal
/// one the higher percent stays.
fn merge(held: &mut Option<Window>, new: Option<RateWindow>) -> bool {
    let Some(new) = new else {
        return false;
    };
    let new = Window {
        used_percent: new.used_percent.clamp(0.0, 100.0),
        resets_at: new.resets_at.saturating_mul(1000),
    };
    let newer = held.as_ref().is_none_or(|held| {
        new.resets_at > held.resets_at
            || (new.resets_at == held.resets_at && new.used_percent > held.used_percent)
    });
    if newer {
        *held = Some(new);
    }
    newer
}

impl AgentUsage {
    /// Starts from the kept reading; a file that cannot be read means none.
    pub fn load(options: Options) -> Self {
        let reading = Service::host()
            .read(&options.path, 0)
            .ok()
            .and_then(|(data, _)| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            options,
            state: Mutex::new(State {
                reading,
                noticed: None,
            }),
        }
    }

    /// The reading without the windows whose reset has passed, as the CLI shows it.
    pub fn get(&self) -> Snapshot {
        let state = |state: &str| Snapshot {
            state: state.to_owned(),
            ..Snapshot::default()
        };
        if !(self.options.enabled)() {
            return state(STATE_OFF);
        }
        let now = self.now_ms();
        let held = lock(&self.state);
        let live = |window: &Option<Window>| window.clone().filter(|w| w.resets_at > now);
        let five_hour = live(&held.reading.five_hour);
        let seven_day = live(&held.reading.seven_day);
        if five_hour.is_none() && seven_day.is_none() {
            return state(STATE_WAITING);
        }
        Snapshot {
            five_hour,
            seven_day,
            updated_at: held.reading.updated_at,
            ..state(STATE_OK)
        }
    }

    fn now_ms(&self) -> i64 {
        self.options.clock.now().timestamp().as_millisecond()
    }

    /// A failed write only costs the reading after a restart.
    fn keep(&self, reading: &Reading) {
        let options = WriteOptions {
            mode: Some(0o600),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        let written = serde_json::to_vec(reading)
            .map_err(|error| error.to_string())
            .and_then(|data| {
                Service::host()
                    .write(&self.options.path, &data, &options)
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = written {
            tracing::warn!(scope = "usage", %error, "agent usage: persist");
        }
    }
}

impl Usage for AgentUsage {
    fn usage(&self, _terminal_id: &str, limits: RateLimits) {
        if !(self.options.enabled)() {
            return;
        }
        let due = {
            let mut state = lock(&self.state);
            let five = merge(&mut state.reading.five_hour, limits.five_hour);
            let seven = merge(&mut state.reading.seven_day, limits.seven_day);
            if !five && !seven {
                return;
            }
            state.reading.updated_at = self.now_ms();
            self.keep(&state.reading);
            let now = self.options.clock.instant();
            let due = state
                .noticed
                .is_none_or(|last| now.duration_since(last) >= NOTICE_INTERVAL);
            if due {
                state.noticed = Some(now);
            }
            due
        };
        if due {
            (self.options.changed)();
        }
    }
}

#[cfg(test)]
mod tests;

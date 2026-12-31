//! The Rust backend put together: one line per service.

#![forbid(unsafe_code)]

mod data;

use std::sync::Arc;

use kira_backend::Backend;
use kira_service::Config;
pub use kira_service::{BuildError, Clock, Running, Service, SystemClock, Upstream};

// Declared ahead of the code, so that the lock file is settled. Each line goes with its first use.
use kira_wire as _;
use tracing as _;

/// Every method of the app. Empty until `kira-wire` lists them: until then a method without a
/// service answers as an unknown one.
const KNOWN: &[&str] = &[];

/// One field per part a test program replaces, each with its real value by default. A service crate
/// holds no test code.
pub struct Seams {
    pub clock: Arc<dyn Clock>,
}

impl Default for Seams {
    fn default() -> Self {
        Self {
            clock: Arc::new(SystemClock),
        }
    }
}

#[derive(Default)]
pub struct Options {
    /// The Go program, which serves the data services.
    pub upstream: Option<Upstream>,
    pub seams: Seams,
    /// Services of the program itself, beside the app's.
    pub services: Vec<Arc<dyn Service>>,
    /// What the backend lists as running.
    pub running: Running,
}

/// Starts the backend the app holds.
pub fn start(options: Options) -> Result<Arc<dyn Backend>, BuildError> {
    kira_service::start(config(options, KNOWN))
}

fn config(options: Options, known: &'static [&'static str]) -> Config {
    // The app's services come first, one line each.
    let mut services: Vec<Arc<dyn Service>> = Vec::new();
    services.extend(options.services);
    Config {
        services,
        data: data::SERVICES,
        known,
        upstream: options.upstream,
        clock: options.seams.clock,
        running: options.running,
        ..Config::default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use kira_backend::fake::Fake;
    use kira_backend::{CallError, codes};
    use kira_service::NOT_PORTED;
    use kira_wire::Json;

    use super::*;

    /// The method names the generated wire declares.
    fn methods() -> Vec<&'static str> {
        include_str!("../../kira-wire/src/generated/bridge.rs")
            .split("Method::new(\"")
            .skip(1)
            .filter_map(|rest| rest.split_once('"').map(|(name, _)| name))
            .collect()
    }

    #[test]
    fn every_method_has_exactly_one_answerer() {
        let names: &'static [&'static str] = methods().leak();
        assert!(
            names.contains(&"LifecycleService.QuitStatus"),
            "no method list"
        );
        let data = Fake::new();
        data.answer_later();
        let upstream = Some(Upstream::new(data.clone()));
        let options = Options {
            upstream,
            ..Options::default()
        };
        let backend = kira_service::start(config(options, names)).unwrap();
        let mut relayed = BTreeSet::new();
        for &name in names {
            let call = backend.call_raw(name, Json::Array(Vec::new()));
            let service = name.split_once('.').unwrap().0;
            if data::SERVICES.contains(&service) {
                relayed.insert(name);
                // Dropped here: the data program answers nothing in this test.
                continue;
            }
            match call.wait_blocking() {
                Err(CallError::Remote(error)) => {
                    assert_ne!(error.code, codes::UNKNOWN_METHOD, "{name}");
                    if error.code == NOT_PORTED {
                        assert_eq!(error.message, format!("{name} is not ported yet"));
                    }
                }
                // A Rust service answered.
                Ok(_) => {}
                Err(error) => panic!("{name}: {error}"),
            }
        }
        for service in data::SERVICES {
            assert!(
                relayed
                    .iter()
                    .any(|name| name.starts_with(&format!("{service}."))),
                "{service} is no service of the app"
            );
        }
        backend.shutdown();
    }
}

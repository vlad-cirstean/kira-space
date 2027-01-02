//! Planning over the doubles: saved secrets that a test sets, and one agent.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use kira_agent_texts::Defaults;
use kira_svc_scriptruns::plan::Planner;
use kira_svc_scriptruns::seams::{Scripts, Tasks};
use kira_svc_scripts::model::StoreError;
use kira_svc_scripts::rows::{ParamSecrets, SecretValues};
use kira_wire::Secret;
use kira_wire::scripts::{CustomScript, Param};
use kira_wire::secrets::Status;
use tokio_util::sync::CancellationToken;

/// Every script has this one saved secret, named `token`.
pub(crate) struct Saved(pub(crate) Mutex<String>);

impl ParamSecrets for Saved {
    fn status(&self) -> Status {
        Status::default()
    }

    fn names(&self) -> Result<HashMap<String, Vec<String>>, StoreError> {
        Ok(HashMap::new())
    }

    fn values(&self, _id: &str) -> Result<SecretValues, StoreError> {
        let value = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(SecretValues {
            values: BTreeMap::from([("token".to_owned(), Secret(value.clone()))]),
            unreadable: BTreeMap::new(),
        })
    }

    fn set(&self, _: &str, _: &[String], _: &[(String, Secret)]) -> Result<(), StoreError> {
        Ok(())
    }

    fn prune(&self, _: &str, _: &[String]) -> Result<(), StoreError> {
        Ok(())
    }
}

/// No environment source, no smart run going and no data folder; a test sets what it needs.
pub(crate) fn planner(
    scripts: Arc<dyn Scripts>,
    tasks: Option<Arc<dyn Tasks>>,
    saved: &str,
) -> Planner {
    Planner {
        scripts,
        saved: Arc::new(Saved(Mutex::new(saved.to_owned()))),
        environment: None,
        tasks,
        agents: crate::agents::selector(),
        servers: crate::servers::servers(),
        texts: Arc::new(Defaults),
        smart_running: Box::new(|| 0),
        home: PathBuf::from("/nonexistent"),
        closing: CancellationToken::new(),
    }
}

/// A script `s1` with one saved secret parameter, named `token`.
pub(crate) fn secret_script(kind: &str, command: &str) -> CustomScript {
    CustomScript {
        id: "s1".to_owned(),
        name: "Deploy".to_owned(),
        kind: kind.to_owned(),
        command: command.to_owned(),
        params: vec![Param {
            name: "token".to_owned(),
            r#type: "text".to_owned(),
            secret: true,
            ..Param::default()
        }],
        saved_secrets: vec!["token".to_owned()],
        ..CustomScript::default()
    }
}

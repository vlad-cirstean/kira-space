//! One call into each of the backend's services, typed by the generated code.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::common::{self, Home, TestResult};
use kira_backend::fake::FakeHost;
use kira_backend::{Backend, CallError};
use kira_wire::{Method, bridge};
use serde::Serialize;
use serde::de::DeserializeOwned;

type Invoke = Box<dyn Fn(&(dyn Backend + 'static)) -> Result<(), CallError>>;

struct Row {
    method: &'static str,
    /// The error code the default arguments earn; `None` for a result.
    refused: Option<&'static str>,
    invoke: Invoke,
}

/// Calls `method` with default arguments and expects a result of its type.
fn row<A, R>(method: Method<A, R>) -> Row
where
    A: Serialize + Default + 'static,
    R: DeserializeOwned + 'static,
{
    Row {
        method: method.name(),
        refused: None,
        invoke: Box::new(move |backend| {
            backend.call(method, A::default()).wait_blocking().map(drop)
        }),
    }
}

impl Row {
    fn refused(mut self, code: &'static str) -> Self {
        self.refused = Some(code);
        self
    }
}

fn table() -> Vec<Row> {
    vec![
        row(bridge::ADE_TASK_SERVICE_BOARD),
        row(bridge::AGENT_CONTEXT_SERVICE_GET),
        row(bridge::AGENT_NOTIFY_SERVICE_REPORT_FOCUS).refused("E_INTERNAL"),
        row(bridge::AGENT_PORT_SERVICE_LIST),
        row(bridge::AGENT_SERVICE_INFO),
        row(bridge::AGENT_SETTINGS_SERVICE_GET),
        row(bridge::AGENT_USAGE_SERVICE_GET),
        row(bridge::API_CONFIG_SERVICE_VIEW),
        row(bridge::APP_SERVICE_INFO),
        row(bridge::APPROVALS_SERVICE_LIST),
        row(bridge::CAPTURE_SERVICE_STATUS),
        row(bridge::CODE_WORKSPACE_SERVICE_LIST_REPOS),
        row(bridge::COLLECTIONS_SERVICE_LIST),
        row(bridge::CONFIG_SYNC_SERVICE_STATUS),
        row(bridge::CONNECTION_CONFIG_SERVICE_VIEW),
        row(bridge::CONNECTIONS_SERVICE_LIST),
        row(bridge::CONSOLE_SERVICE_EXPLAIN).refused("E_CONTRACT"),
        row(bridge::CUSTOM_SCRIPTS_SERVICE_LIST),
        row(bridge::DATA_GRIP_SERVICE_SCAN).refused("E_CONTRACT"),
        row(bridge::DB_MCP_SERVICE_STATUS),
        row(bridge::DOCKER_SERVICE_STATUS),
        row(bridge::ENVIRONMENTS_SERVICE_LIST),
        row(bridge::FILE_HANDLERS_SERVICE_STATUS),
        row(bridge::FILES_SERVICE_CHOOSE_FOLDER),
        row(bridge::FILTERS_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::GIT_CREDENTIAL_SERVICE_PENDING),
        row(bridge::GIT_HOST_SERVICE_PROVIDERS),
        row(bridge::GIT_SERVICE_APP_INIT),
        row(bridge::GRPC_HISTORY_SERVICE_LIST),
        row(bridge::GRPC_SERVICE_DESCRIBE).refused("E_CONTRACT"),
        row(bridge::HOSTS_SERVICE_LIST),
        row(bridge::HTTP_SERVICE_CLEAR_COOKIES),
        row(bridge::KEEP_AWAKE_SERVICE_STATUS),
        row(bridge::KEPT_VARS_SERVICE_LIST),
        row(bridge::LAYOUT_SERVICE_GET_ALL),
        row(bridge::LIFECYCLE_SERVICE_QUIT_STATUS),
        row(bridge::LINK_SERVICE_OPEN_EXTERNAL).refused("E_BAD_REQUEST"),
        row(bridge::LLM_PROMPTS_SERVICE_LIST),
        row(bridge::MASK_RULES_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::MOBILE_ACCESS_SERVICE_STATUS),
        row(bridge::OPENED_FILES_SERVICE_IS_FILES_WINDOW).refused("E_CONTRACT"),
        row(bridge::OPS_SERVICE_RECENT).refused("E_CONTRACT"),
        row(bridge::PREPARED_SERVICE_TAKE).refused("E_CONTRACT"),
        row(bridge::PROMPTS_SERVICE_LIST),
        row(bridge::PROOF_SERVICE_SHOT_LOCATION),
        row(bridge::QUERIES_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::REPO_CONFIG_SERVICE_LIST),
        row(bridge::RESPONSE_HISTORY_SERVICE_LIST),
        row(bridge::SCHEMA_SERVICE_GET).refused("E_CONTRACT"),
        row(bridge::SCRIPT_RUNS_SERVICE_LIST),
        row(bridge::SESSION_RESTORE_SERVICE_STATE),
        row(bridge::SETTINGS_SERVICE_GET_ALL),
        row(bridge::TABS_SERVICE_CAPABILITIES),
        row(bridge::TERMINAL_SERVICE_DEFAULT_CWD),
        row(bridge::TREE_SERVICE_CHILDREN).refused("E_CONTRACT"),
        row(bridge::UPDATE_SERVICE_STATUS),
        row(bridge::VARIABLES_EDIT_SERVICE_UNLOCK).refused("E_CONTRACT"),
        row(bridge::VARIABLES_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::WINDOWS_SERVICE_ENSURE).refused("E_CONTRACT"),
        row(bridge::WORK_SERVICE_LIVE),
    ]
}

/// The service of every method in the generated list.
fn generated_services() -> BTreeSet<&'static str> {
    include_str!("../../../kira-wire/src/generated/bridge.rs")
        .split("Method::new(")
        .skip(1)
        .filter_map(|rest| rest.split('"').nth(1)?.split_once('.'))
        .map(|(service, _)| service)
        .collect()
}

#[test]
fn every_service_answers() -> TestResult {
    let _machine = common::shared();
    let table = table();
    let listed: BTreeSet<&str> = table
        .iter()
        .filter_map(|row| row.method.split_once('.').map(|(service, _)| service))
        .collect();
    assert_eq!(listed, generated_services(), "services without a row");

    let home = Home::new()?;
    let backend = home.start(Arc::new(FakeHost::default()))??;
    let wrong: Vec<String> = table
        .iter()
        .filter_map(|row| {
            let outcome = (row.invoke)(backend.as_ref());
            match (&outcome, row.refused) {
                (Ok(()), None) => None,
                (Err(CallError::Remote(error)), Some(code)) if error.code == code => None,
                _ => Some(format!(
                    "{}: {outcome:?}, expected {:?}",
                    row.method, row.refused
                )),
            }
        })
        .collect();
    backend.shutdown();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

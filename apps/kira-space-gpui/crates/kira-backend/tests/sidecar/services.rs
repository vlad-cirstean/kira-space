//! One call into each of the data program's services, typed by the generated code.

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
        row(bridge::API_CONFIG_SERVICE_VIEW),
        row(bridge::COLLECTIONS_SERVICE_LIST),
        row(bridge::CONNECTION_CONFIG_SERVICE_VIEW),
        row(bridge::CONNECTIONS_SERVICE_LIST),
        row(bridge::CONSOLE_SERVICE_EXPLAIN).refused("E_CONTRACT"),
        row(bridge::DATA_GRIP_SERVICE_SCAN).refused("E_CONTRACT"),
        row(bridge::DB_MCP_SERVICE_STATUS),
        row(bridge::ENVIRONMENTS_SERVICE_LIST),
        row(bridge::FILTERS_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::GRPC_HISTORY_SERVICE_LIST),
        row(bridge::GRPC_SERVICE_DESCRIBE).refused("E_CONTRACT"),
        row(bridge::HTTP_SERVICE_CLEAR_COOKIES),
        row(bridge::KEPT_VARS_SERVICE_LIST),
        row(bridge::MASK_RULES_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::PREPARED_SERVICE_TAKE).refused("E_CONTRACT"),
        row(bridge::QUERIES_SERVICE_LIST).refused("E_CONTRACT"),
        row(bridge::RESPONSE_HISTORY_SERVICE_LIST),
        row(bridge::SCHEMA_SERVICE_GET).refused("E_CONTRACT"),
        row(bridge::TREE_SERVICE_CHILDREN).refused("E_CONTRACT"),
        row(bridge::VARIABLES_EDIT_SERVICE_UNLOCK).refused("E_CONTRACT"),
        row(bridge::VARIABLES_SERVICE_LIST).refused("E_CONTRACT"),
    ]
}

/// The services the assembly leaves to the data program.
fn data_services() -> BTreeSet<&'static str> {
    include_str!("../../../kira-assembly/src/data.rs")
        .split('"')
        .skip(1)
        .step_by(2)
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
    assert_eq!(listed, data_services(), "services without a row");

    let home = Home::new()?;
    let backend = home.open(Arc::new(FakeHost::default()))?;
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

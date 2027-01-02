//! The windows a start opens, and which keys are never restored.

use std::collections::HashSet;

use kira_base::ids::new_id;
use kira_service::ServiceError;
use kira_svc_store::Transaction;
use kira_svc_tabs::windows;
use kira_wire::appstorage::WindowRecord;

/// Capture popup, opened files, task files, proof and shared-config review.
const EPHEMERAL: [&str; 5] = [
    CAPTURE_PREFIX,
    "files-",
    "adefiles-",
    "proof-",
    "configsync-",
];
const CAPTURE_PREFIX: &str = "capture-";

pub(crate) struct First {
    pub(crate) record: WindowRecord,
    pub(crate) ephemeral: bool,
}

pub(crate) fn ephemeral_key(key: &str) -> bool {
    EPHEMERAL.iter().any(|prefix| key.starts_with(prefix))
}

/// On a fresh start the never-restored rows of the last run go. A `restarted` backend keeps them,
/// since the app still shows their windows, except capture popups, which the app closed.
pub(crate) fn rows(tx: &Transaction<'_>, restarted: bool) -> Result<Vec<First>, ServiceError> {
    let stored = windows::list(tx)?;
    let reviews: HashSet<String> = {
        let normal: HashSet<&str> = stored.iter().map(|w| w.key.as_str()).collect();
        windows::list_all(tx)?
            .into_iter()
            .map(|w| w.key)
            .filter(|key| !normal.contains(key.as_str()))
            .collect()
    };
    let drop = |key: &str| {
        if restarted {
            key.starts_with(CAPTURE_PREFIX)
        } else {
            ephemeral_key(key) || reviews.contains(key)
        }
    };
    for row in windows::list_all(tx)? {
        if drop(&row.key) {
            windows::delete(tx, &row.key)?;
        }
    }
    let mut records = if restarted {
        windows::list_all(tx)?
    } else {
        windows::list(tx)?
    };
    if records.is_empty() {
        let first = WindowRecord {
            key: new_id(),
            order: 0,
            bounds: None,
        };
        windows::create(tx, &first)?;
        records.push(first);
    }
    Ok(records
        .into_iter()
        .map(|record| First {
            ephemeral: ephemeral_key(&record.key) || reviews.contains(&record.key),
            record,
        })
        .collect())
}

/// A new row after the last one.
pub(crate) fn append(
    tx: &Transaction<'_>,
    key: &str,
    bounds: Option<kira_wire::appstorage::WindowBounds>,
) -> Result<WindowRecord, ServiceError> {
    let order = windows::list_all(tx)?
        .iter()
        .map(|w| w.order + 1)
        .max()
        .unwrap_or(0);
    let record = WindowRecord {
        key: key.to_owned(),
        order,
        bounds,
    };
    windows::create(tx, &record)?;
    Ok(record)
}

/// The row a reopen brings back, the newest one, else a new one.
pub(crate) fn reopened(tx: &Transaction<'_>) -> Result<WindowRecord, ServiceError> {
    match windows::list(tx)?.into_iter().max_by_key(|w| w.order) {
        Some(record) => Ok(record),
        None => append(tx, &new_id(), None),
    }
}

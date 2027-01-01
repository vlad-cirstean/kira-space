//! Finds the session id OpenCode assigned. The CLI lists only the project of its folder, so it
//! runs there; Kira never opens the CLI's database.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use kira_base::time::iso_to_ms;
use kira_files::Service;
use serde::Deserialize;

use crate::opencode::facts::SESSION_ID_PREFIX;
use crate::provider::{SessionQuery, valid_session_id};

#[derive(Deserialize)]
struct Item {
    #[serde(default)]
    id: String,
    #[serde(default)]
    directory: String,
    created: Option<Created>,
}

/// Milliseconds, or an RFC 3339 time.
#[derive(Deserialize)]
#[serde(untagged)]
enum Created {
    Millis(f64),
    Time(String),
}

fn millis(at: SystemTime) -> i64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |since| {
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    })
}

fn same_dir(listed: &str, cwd: &Path) -> bool {
    let listed = Path::new(listed);
    if listed.as_os_str().is_empty() || cwd.as_os_str().is_empty() {
        return false;
    }
    let host = Service::host();
    listed == cwd
        || matches!(
            (host.resolve(listed), host.resolve(cwd)),
            (Ok(a), Ok(b)) if a == b
        )
}

/// The one listed session of `query`, empty when there is none or more than one. `None`: the
/// output is not a session list.
pub(super) fn parse_session_list(out: &str, query: &SessionQuery<'_>) -> Option<String> {
    let items: Vec<Item> = serde_json::from_str(out).ok()?;
    let since = millis(query.since);
    let mut found = items.into_iter().filter(|item| {
        let created = match &item.created {
            Some(Created::Millis(at)) => Some(*at as i64),
            Some(Created::Time(at)) => iso_to_ms(at).ok(),
            None => None,
        };
        item.id.starts_with(SESSION_ID_PREFIX)
            && valid_session_id(&item.id)
            && same_dir(&item.directory, query.cwd)
            && created.is_some_and(|at| at >= since)
            && !(query.taken)(&item.id)
    });
    Some(match (found.next(), found.next()) {
        (Some(only), None) => only.id,
        _ => String::new(),
    })
}

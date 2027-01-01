//! Compose dependencies: the start order and the wait for a healthy one.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use kira_base::clock::deadline;
use tokio::time::{sleep, timeout_at};

use super::Entry;
use super::reconcile::sort_entries;
use crate::engine::{Client, escape};
use crate::raw::{self, Inspect};

/// The longest wait for a `service_healthy` dependency.
pub const HEALTH_WAIT: Duration = Duration::from_secs(60);
const HEALTH_POLL: Duration = Duration::from_millis(500);

/// The label's `service:condition[:required]` entries.
pub fn depends_on(label: &str) -> BTreeMap<&str, &str> {
    label
        .split(',')
        .filter_map(|part| {
            let mut fields = part.trim().split(':');
            let service = fields.next().filter(|service| !service.is_empty())?;
            Some((service, fields.next().unwrap_or_default()))
        })
        .collect()
}

/// Standalone containers first by name, then each compose project in `depends_on` order.
pub fn order(entries: Vec<Entry>) -> Vec<Entry> {
    let mut alone = Vec::new();
    let mut projects: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for entry in entries {
        if entry.compose_project.is_empty() {
            alone.push(entry);
        } else {
            let project = entry.compose_project.clone();
            projects.entry(project).or_default().push(entry);
        }
    }
    sort_entries(&mut alone);
    for entries in projects.into_values() {
        alone.extend(order_project(entries));
    }
    alone
}

/// A dependency cycle leaves the name order.
fn order_project(mut entries: Vec<Entry>) -> Vec<Entry> {
    sort_entries(&mut entries);
    let mut deps: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
    for entry in &entries {
        deps.entry(&entry.compose_service)
            .or_default()
            .extend(depends_on(&entry.depends_on).into_keys());
    }
    let mut rank: BTreeMap<String, usize> = BTreeMap::new();
    let mut remaining: HashSet<&str> = deps.keys().copied().collect();
    for level in 0.. {
        if remaining.is_empty() {
            break;
        }
        let ready: Vec<&str> = remaining
            .iter()
            .copied()
            .filter(|service| {
                deps[service]
                    .iter()
                    .all(|dep| dep == service || !remaining.contains(dep))
            })
            .collect();
        if ready.is_empty() {
            return entries;
        }
        for service in ready {
            rank.insert(service.to_owned(), level);
            remaining.remove(service);
        }
    }
    entries.sort_by_key(|entry| rank.get(&entry.compose_service).copied());
    entries
}

/// Returns once the container of `path` is healthy, or has no health to report.
async fn healthy(client: &Client, path: &str) {
    loop {
        let Ok(inspect) = client.get_json(path).await else {
            return;
        };
        let state = raw::read::<Inspect>(inspect).and_then(|inspect| inspect.state);
        let Some((running, Some(health))) = state.map(|s| (s.running, s.health)) else {
            return;
        };
        if !running || health.status == "healthy" {
            return;
        }
        sleep(HEALTH_POLL).await;
    }
}

async fn wait_healthy(client: &Client, dependency: &Entry, limit: Duration) -> Result<(), String> {
    let path = escape(&dependency.id, false)
        .map(|id| format!("/containers/{id}/json"))
        .map_err(|error| error.to_string())?;
    timeout_at(deadline(limit), healthy(client, &path))
        .await
        .map_err(|_| format!("dependency {} did not become healthy", dependency.name))
}

/// Fails when a dependency of `entry` among `all` failed to start or stays unhealthy; one outside
/// `all` passes.
pub async fn wait_dependencies(
    client: &Client,
    entry: &Entry,
    all: &[Entry],
    failed: &HashSet<String>,
    limit: Duration,
) -> Result<(), String> {
    if entry.compose_project.is_empty() {
        return Ok(());
    }
    for (service, condition) in depends_on(&entry.depends_on) {
        let dependencies = all.iter().filter(|other| {
            other.compose_project == entry.compose_project && other.compose_service == service
        });
        for dependency in dependencies {
            if failed.contains(&dependency.id) {
                return Err(format!("dependency {} did not start", dependency.name));
            }
            if condition == "service_healthy" {
                wait_healthy(client, dependency, limit).await?;
            }
        }
    }
    Ok(())
}

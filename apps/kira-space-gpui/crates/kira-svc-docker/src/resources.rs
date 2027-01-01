//! Lists and details, from raw engine answers to the wire's rows.

use std::collections::BTreeMap;

use kira_wire::docker::{
    Container, ContainerDetail, Image, Mount, Network, NetworkAttachment, Port, Volume,
};
use serde_json::Value;

use crate::engine::{Client, EngineError};
use crate::origin::{COMPOSE_PROJECT, COMPOSE_SERVICE, origin_of};
use crate::raw::{self, ContainerRow, ImageRow, Inspect, NetworkRow, VolumeRow};

pub fn trim_name(names: &[String]) -> String {
    let first = names.first().map(String::as_str).unwrap_or_default();
    first.strip_prefix('/').unwrap_or(first).to_owned()
}

pub fn container_from_row(row: &ContainerRow) -> Container {
    let name = trim_name(&row.names);
    let (origin, origin_name) = origin_of(&row.labels, &name);
    let label = |key: &str| row.labels.get(key).cloned().unwrap_or_default();
    Container {
        id: row.id.clone(),
        image: row.image.clone(),
        image_id: row.image_id.clone(),
        state: row.state.clone(),
        status: row.status.clone(),
        created: row.created,
        ports: row
            .ports
            .iter()
            .map(|port| Port {
                ip: port.ip.clone(),
                private_port: port.private_port,
                public_port: port.public_port,
                r#type: port.kind.clone(),
            })
            .collect(),
        compose_project: label(COMPOSE_PROJECT),
        compose_service: label(COMPOSE_SERVICE),
        origin: origin.to_owned(),
        origin_name,
        networks: row.network_settings.networks.keys().cloned().collect(),
        name,
    }
}

pub async fn container_rows(client: &Client, all: bool) -> Result<Vec<ContainerRow>, EngineError> {
    let path = if all {
        "/containers/json?all=1"
    } else {
        "/containers/json"
    };
    Ok(raw::rows(client.get_json(path).await?))
}

pub async fn containers(client: &Client, all: bool) -> Result<Vec<Container>, EngineError> {
    let rows = container_rows(client, all).await?;
    Ok(rows.iter().map(container_from_row).collect())
}

/// The names of the containers of `rows` that `keys` names something of.
fn used_by(
    rows: &[ContainerRow],
    keys: impl Fn(&ContainerRow) -> Vec<String>,
) -> BTreeMap<String, Vec<String>> {
    let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in rows {
        for key in keys(row) {
            used.entry(key).or_default().push(trim_name(&row.names));
        }
    }
    used
}

pub async fn images(client: &Client) -> Result<Vec<Image>, EngineError> {
    let rows: Vec<ImageRow> = raw::rows(client.get_json("/images/json").await?);
    let mut in_use: BTreeMap<String, i64> = BTreeMap::new();
    for container in container_rows(client, true).await? {
        *in_use.entry(container.image_id).or_default() += 1;
    }
    Ok(rows
        .into_iter()
        .map(|row| {
            let tags: Vec<String> = row
                .repo_tags
                .into_iter()
                .filter(|tag| tag != "<none>:<none>")
                .collect();
            Image {
                containers: in_use.get(&row.id).copied().unwrap_or_default(),
                dangling: tags.is_empty(),
                size: row.size,
                created: row.created,
                id: row.id,
                tags,
            }
        })
        .collect())
}

/// `/volumes` answers an object that holds the list.
pub(crate) fn volume_rows(mut answer: Value) -> Vec<VolumeRow> {
    answer
        .get_mut("Volumes")
        .map(Value::take)
        .map(raw::rows)
        .unwrap_or_default()
}

pub async fn volumes(client: &Client) -> Result<Vec<Volume>, EngineError> {
    let rows = volume_rows(client.get_json("/volumes").await?);
    let containers = container_rows(client, true).await?;
    let mut used = used_by(&containers, |row| {
        row.mounts
            .iter()
            .filter(|mount| !mount.name.is_empty())
            .map(|mount| mount.name.clone())
            .collect()
    });
    Ok(rows
        .into_iter()
        .map(|row| Volume {
            used_by: used.remove(&row.name).unwrap_or_default(),
            name: row.name,
            driver: row.driver,
            mountpoint: row.mountpoint,
            scope: row.scope,
            created: row.created_at,
            labels: row.labels,
        })
        .collect())
}

pub async fn networks(client: &Client) -> Result<Vec<Network>, EngineError> {
    let rows: Vec<NetworkRow> = raw::rows(client.get_json("/networks").await?);
    let containers = container_rows(client, true).await?;
    let mut used = used_by(&containers, |row| {
        row.network_settings.networks.keys().cloned().collect()
    });
    Ok(rows
        .into_iter()
        .map(|row| {
            let used_by = used.remove(&row.name).unwrap_or_default();
            Network {
                containers: i64::try_from(used_by.len()).unwrap_or(i64::MAX),
                builtin: matches!(row.name.as_str(), "bridge" | "host" | "none"),
                subnets: row
                    .ipam
                    .config
                    .into_iter()
                    .map(|config| config.subnet)
                    .filter(|subnet| !subnet.is_empty())
                    .collect(),
                id: row.id,
                name: row.name,
                driver: row.driver,
                scope: row.scope,
                internal: row.internal,
                used_by,
            }
        })
        .collect())
}

fn rfc3339_seconds(text: &str) -> i64 {
    kira_base::time::iso_to_ms(text).map_or(0, |ms| ms.div_euclid(1000))
}

/// `80/tcp` as its number and protocol.
pub(crate) fn port_of(spec: &str) -> (i64, &str) {
    let (number, protocol) = spec.split_once('/').unwrap_or((spec, "tcp"));
    (number.parse().unwrap_or_default(), protocol)
}

fn detail_ports(inspect: &Inspect) -> Vec<Port> {
    let Some(settings) = &inspect.network_settings else {
        return Vec::new();
    };
    let mut ports: Vec<Port> = settings
        .ports
        .iter()
        .flat_map(|(spec, bindings)| {
            let (private_port, protocol) = port_of(spec);
            bindings.iter().map(move |binding| Port {
                ip: binding.host_ip.clone(),
                private_port,
                public_port: binding.host_port.parse().unwrap_or_default(),
                r#type: protocol.to_owned(),
            })
        })
        .collect();
    ports.sort_by_key(|port| (port.private_port, port.public_port));
    ports
}

/// `raw` is the inspect answer as the view shows it.
pub fn detail_from_inspect(inspect: &Inspect, raw: String) -> ContainerDetail {
    let mut detail = ContainerDetail {
        raw,
        ..ContainerDetail::default()
    };
    let name = inspect.name.strip_prefix('/').unwrap_or(&inspect.name);
    let mut container = Container {
        id: inspect.id.clone(),
        name: name.to_owned(),
        image_id: inspect.image.clone(),
        created: rfc3339_seconds(&inspect.created),
        ports: detail_ports(inspect),
        ..Container::default()
    };
    if let Some(state) = &inspect.state {
        container.state.clone_from(&state.status);
        container.status.clone_from(&state.status);
        detail.started_at.clone_from(&state.started_at);
        detail.finished_at.clone_from(&state.finished_at);
        detail.exit_code = state.exit_code;
        if let Some(health) = &state.health {
            detail.health.clone_from(&health.status);
        }
    }
    if let Some(config) = &inspect.config {
        container.image.clone_from(&config.image);
        let label = |key: &str| config.labels.get(key).cloned().unwrap_or_default();
        container.compose_project = label(COMPOSE_PROJECT);
        container.compose_service = label(COMPOSE_SERVICE);
        let (origin, origin_name) = origin_of(&config.labels, name);
        container.origin = origin.to_owned();
        container.origin_name = origin_name;
        detail.command.clone_from(&config.cmd);
        detail.entrypoint.clone_from(&config.entrypoint);
        detail.env.clone_from(&config.env);
        detail.working_dir.clone_from(&config.working_dir);
        detail.user.clone_from(&config.user);
        detail.tty = config.tty;
        detail.labels.clone_from(&config.labels);
    }
    if let Some(host) = &inspect.host_config {
        let policy = &host.restart_policy;
        detail.restart_policy.clone_from(&policy.name);
        if policy.maximum_retry_count > 0 {
            detail.restart_policy = format!("{}:{}", policy.name, policy.maximum_retry_count);
        }
    }
    detail.mounts = inspect
        .mounts
        .iter()
        .map(|mount| Mount {
            r#type: mount.kind.clone(),
            name: mount.name.clone(),
            source: mount.source.clone(),
            destination: mount.destination.clone(),
            mode: mount.mode.clone(),
            rw: mount.rw,
        })
        .collect();
    if let Some(settings) = &inspect.network_settings {
        container.networks = settings.networks.keys().cloned().collect();
        detail.network_attachments = settings
            .networks
            .iter()
            .map(|(network, endpoint)| NetworkAttachment {
                network: network.clone(),
                ip_address: endpoint.ip_address.clone(),
                gateway: endpoint.gateway.clone(),
                mac_address: endpoint.mac_address.clone(),
                aliases: endpoint.aliases.clone(),
            })
            .collect();
    }
    detail.container = container;
    detail
}

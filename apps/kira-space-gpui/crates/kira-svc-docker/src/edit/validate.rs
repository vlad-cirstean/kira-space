//! The checks of the editor's form, with the engine's rules.

use std::collections::HashSet;
use std::net::IpAddr;

use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend::{
    CoreDockerEditAliasesUnsupportedBody, CoreDockerEditDuplicateMountBody,
    CoreDockerEditDuplicatePortBody, CoreDockerEditNetworksFixedBody,
};
use kira_service::{ServiceError, codes};
use kira_wire::docker::{EditNetwork, EditSpec, InPlaceSpec, RecreateSpec, Resources};

use super::spec::is_networkless;

const MIN_MEMORY: i64 = 6 << 20;

/// A refused value; `field` lets the editor mark the input.
fn invalid(field: &str, text: impl std::fmt::Display) -> ServiceError {
    ServiceError::text(codes::BAD_REQUEST, text).with_details(serde_json::json!({ "field": field }))
}

/// `[a-zA-Z0-9][a-zA-Z0-9_.-]+`
fn valid_name(name: &str) -> bool {
    name.len() > 1
        && name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

/// `0-2,4`
fn valid_cpuset(set: &str) -> bool {
    let number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    set.split(',').all(|part| match part.split_once('-') {
        Some((from, to)) => number(from) && number(to),
        None => number(part),
    })
}

/// The engine library's own check and texts.
fn restart_refusal(name: &str, max_retries: i64) -> Option<String> {
    match name {
        "always" | "unless-stopped" | "no" if max_retries != 0 => {
            let mut text =
                "invalid restart policy: maximum retry count can only be used with 'on-failure'"
                    .to_owned();
            if max_retries < 0 {
                text.push_str(" and cannot be negative");
            }
            Some(text)
        }
        "on-failure" if max_retries < 0 => {
            Some("invalid restart policy: maximum retry count cannot be negative".to_owned())
        }
        "always" | "unless-stopped" | "no" | "on-failure" | "" => None,
        other => Some(format!(
            "invalid restart policy: unknown policy '{other}'; use one of 'no', 'always', \
             'on-failure', or 'unless-stopped'"
        )),
    }
}

/// `wanted` against the live `current`.
pub fn validate_in_place(current: &EditSpec, wanted: &InPlaceSpec) -> Result<(), ServiceError> {
    if !valid_name(&wanted.name) {
        return Err(invalid(
            "name",
            catalog::CORE_DOCKER_EDIT_NAME_INVALID_BODY.text(),
        ));
    }
    validate_resources(&wanted.resources)?;
    validate_clears(&current.in_place.resources, &wanted.resources)?;
    if let Some(text) = restart_refusal(&wanted.restart.name, wanted.restart.max_retries) {
        return Err(invalid("restart", text));
    }
    if current.auto_remove && wanted.restart != current.in_place.restart {
        let text = catalog::CORE_DOCKER_EDIT_RESTART_AUTO_REMOVE_BODY.text();
        return Err(invalid("restart", text));
    }
    validate_networks(current, &wanted.networks)
}

fn validate_resources(r: &Resources) -> Result<(), ServiceError> {
    let (field, message) = if r.memory < 0 || r.memory_reservation < 0 {
        ("memory", catalog::CORE_DOCKER_EDIT_MEMORY_NEGATIVE_BODY)
    } else if r.memory != 0 && r.memory < MIN_MEMORY {
        ("memory", catalog::CORE_DOCKER_EDIT_MEMORY_MINIMUM_BODY)
    } else if r.memory != 0 && r.memory_reservation > r.memory {
        (
            "memoryReservation",
            catalog::CORE_DOCKER_EDIT_RESERVATION_EXCEEDS_BODY,
        )
    } else if r.memory_swap < -1 || !matches!(r.memory_swap, -1 | 0) && r.memory_swap < r.memory {
        ("memorySwap", catalog::CORE_DOCKER_EDIT_SWAP_INVALID_BODY)
    } else if r.cpu_shares != 0 && r.cpu_shares < 2 {
        (
            "cpuShares",
            catalog::CORE_DOCKER_EDIT_CPU_SHARES_INVALID_BODY,
        )
    } else if r.blkio_weight != 0 && !(10..=1000).contains(&r.blkio_weight) {
        (
            "blkioWeight",
            catalog::CORE_DOCKER_EDIT_BLKIO_WEIGHT_INVALID_BODY,
        )
    } else if r.nano_cpus < 0 {
        ("nanoCpus", catalog::CORE_DOCKER_EDIT_CPUS_NEGATIVE_BODY)
    } else if r.nano_cpus != 0 && (r.cpu_quota != 0 || r.cpu_period != 0) {
        ("nanoCpus", catalog::CORE_DOCKER_EDIT_CPUS_AND_QUOTA_BODY)
    } else if r.cpu_quota < 0 || (r.cpu_quota != 0 && r.cpu_quota < 1000) {
        ("cpuQuota", catalog::CORE_DOCKER_EDIT_CPU_QUOTA_INVALID_BODY)
    } else if r.cpu_period != 0 && !(1000..=1_000_000).contains(&r.cpu_period) {
        (
            "cpuPeriod",
            catalog::CORE_DOCKER_EDIT_CPU_PERIOD_INVALID_BODY,
        )
    } else if !r.cpuset_cpus.is_empty() && !valid_cpuset(&r.cpuset_cpus) {
        ("cpusetCpus", catalog::CORE_DOCKER_EDIT_CPUSET_INVALID_BODY)
    } else if !r.cpuset_mems.is_empty() && !valid_cpuset(&r.cpuset_mems) {
        ("cpusetMems", catalog::CORE_DOCKER_EDIT_CPUSET_INVALID_BODY)
    } else if r.pids_limit < 0 {
        ("pidsLimit", catalog::CORE_DOCKER_EDIT_PIDS_NEGATIVE_BODY)
    } else {
        return Ok(());
    };
    Err(invalid(&format!("resources.{field}"), message.text()))
}

/// The engine reads zero as "unchanged", so a limit cannot be removed in place.
fn validate_clears(c: &Resources, r: &Resources) -> Result<(), ServiceError> {
    let no_cpus = r.nano_cpus == 0;
    let cleared = [
        ("cpuShares", c.cpu_shares != 0 && r.cpu_shares == 0),
        ("nanoCpus", c.nano_cpus != 0 && no_cpus && r.cpu_quota == 0),
        ("cpuQuota", c.cpu_quota != 0 && r.cpu_quota == 0 && no_cpus),
        (
            "cpuPeriod",
            c.cpu_period != 0 && r.cpu_period == 0 && no_cpus,
        ),
        (
            "cpusetCpus",
            !c.cpuset_cpus.is_empty() && r.cpuset_cpus.is_empty(),
        ),
        (
            "cpusetMems",
            !c.cpuset_mems.is_empty() && r.cpuset_mems.is_empty(),
        ),
        ("memory", c.memory != 0 && r.memory == 0),
        (
            "memoryReservation",
            c.memory_reservation != 0 && r.memory_reservation == 0,
        ),
        ("memorySwap", c.memory_swap != 0 && r.memory_swap == 0),
        ("blkioWeight", c.blkio_weight != 0 && r.blkio_weight == 0),
    ];
    if let Some((field, _)) = cleared.into_iter().find(|(_, cleared)| *cleared) {
        let text = catalog::CORE_DOCKER_EDIT_LIMIT_REMOVE_RECREATE_BODY.text();
        return Err(invalid(&format!("resources.{field}"), text));
    }
    let to_quota = c.nano_cpus != 0 && (r.cpu_quota != 0 || r.cpu_period != 0);
    let to_cpus = (c.cpu_quota != 0 || c.cpu_period != 0) && r.nano_cpus != 0;
    if to_quota || to_cpus {
        let text = catalog::CORE_DOCKER_EDIT_CPU_SWITCH_RECREATE_BODY.text();
        return Err(invalid("resources.nanoCpus", text));
    }
    Ok(())
}

fn validate_networks(current: &EditSpec, networks: &[EditNetwork]) -> Result<(), ServiceError> {
    let mut seen = HashSet::new();
    for network in networks {
        if network.name.is_empty() || !seen.insert(network.name.as_str()) {
            let text = catalog::CORE_DOCKER_EDIT_NETWORK_NAMES_BODY.text();
            return Err(invalid("networks", text));
        }
        let builtin = matches!(network.name.as_str(), "bridge" | "host" | "none");
        if !network.aliases.is_empty() && builtin {
            let text = CoreDockerEditAliasesUnsupportedBody {
                network: &network.name,
            };
            return Err(invalid(&format!("networks.{}", network.name), text));
        }
    }
    if is_networkless(&current.network_mode) && !same(&current.in_place.networks, networks) {
        let text = CoreDockerEditNetworksFixedBody {
            mode: &current.network_mode,
        };
        return Err(invalid("networks", text));
    }
    Ok(())
}

fn same(a: &[EditNetwork], b: &[EditNetwork]) -> bool {
    a.len() == b.len()
        && a.iter().all(|one| {
            b.iter()
                .any(|other| other.name == one.name && other.aliases == one.aliases)
        })
}

pub fn validate_recreate(
    current: &EditSpec,
    in_place: &InPlaceSpec,
    recreate: &RecreateSpec,
) -> Result<(), ServiceError> {
    if current.auto_remove {
        let text = catalog::CORE_DOCKER_EDIT_AUTO_REMOVE_RECREATE_BODY.text();
        return Err(ServiceError::text(codes::BAD_REQUEST, text));
    }
    if recreate.image.trim().is_empty() {
        let text = catalog::CORE_DOCKER_EDIT_IMAGE_REQUIRED_BODY.text();
        return Err(invalid("recreate.image", text));
    }
    if !valid_name(&in_place.name) {
        return Err(invalid(
            "name",
            catalog::CORE_DOCKER_EDIT_NAME_INVALID_BODY.text(),
        ));
    }
    validate_networks(current, &in_place.networks)?;
    validate_ports(recreate)?;
    validate_mounts(recreate)?;
    let keyed = |entry: &String| {
        entry
            .split_once('=')
            .is_some_and(|(key, _)| !key.is_empty())
    };
    if !recreate.env.iter().all(keyed) {
        let text = catalog::CORE_DOCKER_EDIT_ENV_ENTRY_BODY.text();
        return Err(invalid("recreate.env", text));
    }
    Ok(())
}

fn validate_ports(recreate: &RecreateSpec) -> Result<(), ServiceError> {
    let refuse = |text: &dyn std::fmt::Display| Err(invalid("recreate.ports", text));
    for (at, port) in recreate.ports.iter().enumerate() {
        if !(1..=65535).contains(&port.container_port) {
            return refuse(&catalog::CORE_DOCKER_EDIT_CONTAINER_PORT_RANGE_BODY.text());
        }
        if !matches!(port.proto.as_str(), "tcp" | "udp" | "sctp") {
            return refuse(&catalog::CORE_DOCKER_EDIT_PROTOCOL_INVALID_BODY.text());
        }
        if recreate.ports[..at].contains(port) {
            return refuse(&CoreDockerEditDuplicatePortBody {
                port: &port.container_port,
                protocol: &port.proto,
            });
        }
        if !port.host_port.is_empty() && port.host_port.parse::<u16>().is_err() {
            return refuse(&catalog::CORE_DOCKER_EDIT_HOST_PORT_RANGE_BODY.text());
        }
        if !port.host_ip.is_empty() && port.host_ip.parse::<IpAddr>().is_err() {
            return refuse(&catalog::CORE_DOCKER_EDIT_HOST_IP_INVALID_BODY.text());
        }
    }
    Ok(())
}

fn validate_mounts(recreate: &RecreateSpec) -> Result<(), ServiceError> {
    let refuse = |text: &dyn std::fmt::Display| Err(invalid("recreate.mounts", text));
    let mut targets = HashSet::new();
    for row in &recreate.mounts {
        if !matches!(row.r#type.as_str(), "bind" | "volume") {
            return refuse(&catalog::CORE_DOCKER_EDIT_MOUNT_TYPE_BODY.text());
        }
        if !row.target.starts_with('/') {
            return refuse(&catalog::CORE_DOCKER_EDIT_MOUNT_TARGET_ABSOLUTE_BODY.text());
        }
        if !targets.insert(row.target.as_str()) {
            return refuse(&CoreDockerEditDuplicateMountBody {
                target: &row.target,
            });
        }
        if row.source.is_empty() {
            return refuse(&catalog::CORE_DOCKER_EDIT_MOUNT_SOURCE_REQUIRED_BODY.text());
        }
    }
    Ok(())
}

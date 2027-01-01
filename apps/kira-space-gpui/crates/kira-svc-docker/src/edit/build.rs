//! The create body of a recreate. `Config` and `HostConfig` start as the raw inspected objects and
//! only edited keys are set, so a setting these types do not know survives.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;

use kira_wire::docker::{EditMount, EditNetwork, InPlaceSpec, RecreateSpec};
use serde_json::{Map, Value, json};

use super::spec::{edit_rows, is_networkless, network_mode, shown_mount};
use crate::raw::{self, Inspect};
use kira_base::digest::short_id;

type Object = Map<String, Value>;

/// The old image's own `Config`, taken out when the image changes.
#[derive(Default)]
pub struct ImageDefaults(pub Value);

pub struct Built {
    /// `POST /containers/create`.
    pub body: Value,
    /// Endpoints connected after the create, by network.
    pub extra: BTreeMap<String, Value>,
}

fn object(value: Option<&Value>) -> Object {
    value
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn array<'a>(object: &'a Object, key: &str) -> &'a [Value] {
    object
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

pub fn build(
    raw_inspect: &Value,
    old: Option<&ImageDefaults>,
    in_place: &InPlaceSpec,
    recreate: &RecreateSpec,
) -> Built {
    let inspect: Inspect = raw::read(raw_inspect.clone()).unwrap_or_default();
    let mut config = object(raw_inspect.get("Config"));
    let mut host = object(raw_inspect.get("HostConfig"));
    let was = inspect.config.clone().unwrap_or_default();
    let user_hostname = was.hostname != short_id(&inspect.id);

    config.insert("Image".into(), json!(recreate.image));
    config.insert("User".into(), json!(recreate.user));
    config.insert("Cmd".into(), json!(recreate.cmd));
    config.insert("Entrypoint".into(), json!(recreate.entrypoint));
    config.insert("Env".into(), json!(recreate.env));
    config.insert("Labels".into(), json!(recreate.labels));
    config.insert("Hostname".into(), json!(recreate.hostname));
    if recreate.hostname.is_empty() || !user_hostname {
        config.insert("Domainname".into(), json!(""));
    }
    if let Some(old) = old
        && recreate.image != was.image
    {
        subtract(&mut config, &object(Some(&old.0)));
    }

    let mut exposed = object(config.get("ExposedPorts"));
    let mut bindings: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for port in &recreate.ports {
        let key = format!("{}/{}", port.container_port, port.proto);
        let mut binding = Object::new();
        binding.insert("HostIp".into(), json!(port.host_ip));
        binding.insert("HostPort".into(), json!(port.host_port));
        exposed.insert(key.clone(), json!({}));
        bindings.entry(key).or_default().push(binding.into());
    }
    config.insert("ExposedPorts".into(), exposed.into());
    host.insert("PortBindings".into(), json!(bindings));
    host.insert("CapAdd".into(), json!(recreate.cap_add));
    host.insert("CapDrop".into(), json!(recreate.cap_drop));
    set_limits(&mut host, in_place);
    host.insert("ContainerIDFile".into(), json!(""));
    if let Some(links) = inspect.host_config.as_ref().map(|host| &host.links)
        && !links.is_empty()
    {
        host.insert("Links".into(), json!(normalize_links(links)));
    }
    set_mounts(&mut host, &inspect, &recreate.mounts);

    let mode = inspect
        .host_config
        .as_ref()
        .map(|host| host.network_mode.as_str());
    let mode = network_mode(mode.unwrap_or_default()).to_owned();
    let mut networking = None;
    let mut extra = BTreeMap::new();
    if !is_networkless(&mode) {
        let old_networks = object(
            raw_inspect
                .get("NetworkSettings")
                .and_then(|settings| settings.get("Networks")),
        );
        let primary = if in_place.networks.iter().any(|n| n.name == mode) {
            mode.clone()
        } else {
            in_place
                .networks
                .first()
                .map_or_else(|| "none".to_owned(), |network| network.name.clone())
        };
        if primary != mode {
            host.insert("NetworkMode".into(), json!(primary));
        }
        for network in &in_place.networks {
            let endpoint = endpoint(network, old_networks.get(&network.name));
            if network.name != primary {
                extra.insert(network.name.clone(), endpoint);
                continue;
            }
            // A plain bridge endpoint is what the engine makes by itself.
            let plain = ["IPAMConfig", "Links"]
                .iter()
                .all(|key| endpoint.get(*key).is_none())
                && network.aliases.is_empty();
            if primary != "bridge" || !plain {
                let mut endpoints = Object::new();
                endpoints.insert(primary.clone(), endpoint);
                networking = Some(json!({ "EndpointsConfig": endpoints }));
            }
        }
    }

    let mut body = config;
    body.insert("HostConfig".into(), host.into());
    if let Some(networking) = networking {
        body.insert("NetworkingConfig".into(), networking);
    }
    Built {
        body: body.into(),
        extra,
    }
}

/// The settings of an endpoint, not the live addresses an inspect mixes in.
fn endpoint(network: &EditNetwork, old: Option<&Value>) -> Value {
    let mut out = Object::new();
    out.insert("Aliases".into(), json!(network.aliases));
    if let Some(old) = old {
        for key in ["IPAMConfig", "Links", "DriverOpts"] {
            if let Some(value) = old.get(key).filter(|value| !value.is_null()) {
                out.insert(key.into(), value.clone());
            }
        }
    }
    out.into()
}

fn set_limits(host: &mut Object, in_place: &InPlaceSpec) {
    let r = &in_place.resources;
    for (key, value) in [
        ("CpuShares", r.cpu_shares),
        ("NanoCpus", r.nano_cpus),
        ("CpuQuota", r.cpu_quota),
        ("CpuPeriod", r.cpu_period),
        ("Memory", r.memory),
        ("MemorySwap", r.memory_swap),
        ("MemoryReservation", r.memory_reservation),
        ("BlkioWeight", r.blkio_weight),
    ] {
        host.insert(key.into(), json!(value));
    }
    host.insert("CpusetCpus".into(), json!(r.cpuset_cpus));
    host.insert("CpusetMems".into(), json!(r.cpuset_mems));
    let pids = (r.pids_limit > 0).then_some(r.pids_limit);
    host.insert("PidsLimit".into(), json!(pids));
    host.insert(
        "RestartPolicy".into(),
        json!({
            "Name": in_place.restart.name,
            "MaximumRetryCount": in_place.restart.max_retries,
        }),
    );
}

/// An inspect writes a link as `/target:/container/alias`; a create takes `target:alias`.
fn normalize_links(links: &[String]) -> Vec<String> {
    links
        .iter()
        .map(|link| match link.split_once(':') {
            Some((target, alias)) => {
                let alias = Path::new(alias).file_name().and_then(OsStr::to_str);
                let alias = alias.unwrap_or_default();
                format!("{}:{alias}", target.strip_prefix('/').unwrap_or(target))
            }
            None => link.clone(),
        })
        .collect()
}

fn same_row(a: &EditMount, b: &EditMount) -> bool {
    a.r#type == b.r#type
        && a.source == b.source
        && a.target == b.target
        && a.read_only == b.read_only
}

/// Unchanged rows stay word for word, changed and new ones are rebuilt, deleted ones go; mounts
/// the editor does not show always stay.
fn set_mounts(host: &mut Object, inspect: &Inspect, rows: &[EditMount]) {
    let typed = inspect.host_config.clone().unwrap_or_default();
    let original = edit_rows(&typed);
    let raw_binds = array(host, "Binds").to_vec();
    let raw_mounts = array(host, "Mounts").to_vec();
    let mut binds = Vec::new();
    let mut mounts: Vec<Value> = raw_mounts
        .iter()
        .filter(|mount| {
            let text = |key| mount.get(key).and_then(Value::as_str).unwrap_or_default();
            !shown_mount(text("Type"), text("Source"))
        })
        .cloned()
        .collect();
    for row in rows {
        let (kind, at) = row.key.split_once(':').unwrap_or_default();
        let at: usize = at.parse().unwrap_or_default();
        let unchanged = original
            .iter()
            .any(|old| old.key == row.key && same_row(old, row));
        let source = if kind == "bind" {
            &raw_binds
        } else {
            &raw_mounts
        };
        match source.get(at).filter(|_| unchanged) {
            Some(kept) if kind == "bind" => binds.push(kept.clone()),
            Some(kept) => mounts.push(kept.clone()),
            None => mounts.push(json!({
                "Type": row.r#type,
                "Source": row.source,
                "Target": row.target,
                "ReadOnly": row.read_only,
            })),
        }
    }
    host.insert("Binds".into(), binds.into());
    host.insert("Mounts".into(), mounts.into());
}

/// Drops what came only from the old image, so that the new image's defaults apply.
fn subtract(config: &mut Object, old: &Object) {
    let old_env = array(old, "Env");
    if let Some(Value::Array(env)) = config.get_mut("Env") {
        env.retain(|entry| !old_env.contains(entry));
    }
    for (key, old_key) in [("Labels", "Labels"), ("Volumes", "Volumes")] {
        let old_map = object(old.get(old_key));
        if let Some(Value::Object(map)) = config.get_mut(key) {
            map.retain(|name, value| match old_map.get(name) {
                // A label goes only when its value is the image's too.
                Some(old_value) => key == "Labels" && old_value != value,
                None => true,
            });
        }
    }
    let old_ports = object(old.get("ExposedPorts"));
    if let Some(Value::Object(ports)) = config.get_mut("ExposedPorts") {
        ports.retain(|port, _| !old_ports.contains_key(port));
    }
    for key in ["Cmd", "Entrypoint", "WorkingDir", "User", "Healthcheck"] {
        // Absent and empty are one here.
        let empty = |value: &&Value| match value {
            Value::Null => false,
            Value::String(text) => !text.is_empty(),
            Value::Array(items) => !items.is_empty(),
            _ => true,
        };
        if config.get(key).filter(empty) == old.get(key).filter(empty) {
            config.remove(key);
        }
    }
}

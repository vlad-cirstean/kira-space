//! The editable view of an inspect.

use kira_wire::docker::{
    AnonVolume, EditMount, EditNetwork, EditSpec, InPlaceSpec, PortBinding, RecreateSpec,
    Resources, RestartPolicy,
};

use crate::hex_digest;
use crate::origin::{POD_NAME, SWARM_TASK, origin_of};
use crate::raw::{ContainerRow, HostConfig, Inspect};
use crate::resources::{port_of, trim_name};

pub(super) fn short_id(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

pub(super) fn network_mode(mode: &str) -> &str {
    match mode {
        "" | "default" => "bridge",
        mode => mode,
    }
}

pub(super) fn is_networkless(mode: &str) -> bool {
    mode == "host" || mode == "none" || mode.starts_with("container:")
}

/// A `source:target[:options]` bind string.
fn parse_bind(bind: &str) -> (&str, &str, bool) {
    let mut parts = bind.split(':');
    let first = parts.next().unwrap_or_default();
    let Some(target) = parts.next() else {
        return ("", bind, false);
    };
    let read_only = parts
        .next()
        .is_some_and(|options| options.split(',').any(|option| option == "ro"));
    (first, target, read_only)
}

fn bind_type(source: &str) -> &'static str {
    if source.contains(['/', '\\']) || source.starts_with('.') {
        "bind"
    } else {
        "volume"
    }
}

/// The mount rows the editor shows, keyed by the `HostConfig` entry each came from.
pub(super) fn edit_rows(host: &HostConfig) -> Vec<EditMount> {
    let binds = host.binds.iter().enumerate().map(|(at, bind)| {
        let (source, target, read_only) = parse_bind(bind);
        EditMount {
            key: format!("bind:{at}"),
            r#type: bind_type(source).to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            read_only,
        }
    });
    let mounts = host
        .mounts
        .iter()
        .enumerate()
        .filter(|(_, mount)| shown_mount(&mount.kind, &mount.source))
        .map(|(at, mount)| EditMount {
            key: format!("mount:{at}"),
            r#type: mount.kind.clone(),
            source: mount.source.clone(),
            target: mount.target.clone(),
            read_only: mount.read_only,
        });
    binds.chain(mounts).collect()
}

pub(super) fn shown_mount(kind: &str, source: &str) -> bool {
    matches!(kind, "bind" | "volume") && !source.is_empty()
}

/// `dependents` is filled by the caller.
pub fn spec_from_inspect(inspect: &Inspect) -> EditSpec {
    let name = inspect.name.strip_prefix('/').unwrap_or(&inspect.name);
    let mut spec = EditSpec {
        id: inspect.id.clone(),
        in_place: InPlaceSpec {
            name: name.to_owned(),
            restart: RestartPolicy {
                name: "no".to_owned(),
                max_retries: 0,
            },
            ..InPlaceSpec::default()
        },
        recreate: RecreateSpec::default(),
        network_mode: "bridge".to_owned(),
        ..EditSpec::default()
    };
    if let Some(state) = &inspect.state {
        spec.state.clone_from(&state.status);
    }
    read_config(&mut spec, inspect);
    if let Some(host) = &inspect.host_config {
        read_host(&mut spec, host);
        spec.preserved = preserved(inspect, host);
    }
    read_networks(&mut spec, inspect);
    read_anonymous(&mut spec, inspect);
    spec.base_hash = hash(&spec.in_place, &spec.recreate);
    spec
}

fn read_config(spec: &mut EditSpec, inspect: &Inspect) {
    let Some(config) = &inspect.config else {
        return;
    };
    let recreate = &mut spec.recreate;
    recreate.image.clone_from(&config.image);
    recreate.user.clone_from(&config.user);
    recreate.cmd.clone_from(&config.cmd);
    recreate.entrypoint.clone_from(&config.entrypoint);
    recreate.env.clone_from(&config.env);
    recreate.labels.clone_from(&config.labels);
    if config.hostname != short_id(&inspect.id) {
        recreate.hostname.clone_from(&config.hostname);
    }
    let (origin, origin_name) = origin_of(&config.labels, &spec.in_place.name);
    spec.origin = origin.to_owned();
    spec.origin_name = origin_name;
    let set = |key: &str| {
        config
            .labels
            .get(key)
            .is_some_and(|value| !value.is_empty())
    };
    if set(SWARM_TASK) {
        "swarm".clone_into(&mut spec.managed);
    } else if set(POD_NAME) {
        "kubernetes".clone_into(&mut spec.managed);
    }
}

fn read_host(spec: &mut EditSpec, host: &HostConfig) {
    network_mode(&host.network_mode).clone_into(&mut spec.network_mode);
    spec.auto_remove = host.auto_remove;
    spec.in_place.resources = Resources {
        cpu_shares: host.cpu_shares,
        nano_cpus: host.nano_cpus,
        cpu_quota: host.cpu_quota,
        cpu_period: host.cpu_period,
        cpuset_cpus: host.cpuset_cpus.clone(),
        cpuset_mems: host.cpuset_mems.clone(),
        memory: host.memory,
        memory_swap: host.memory_swap,
        memory_reservation: host.memory_reservation,
        blkio_weight: host.blkio_weight,
        pids_limit: host.pids_limit.unwrap_or_default().max(0),
    };
    if !host.restart_policy.name.is_empty() {
        spec.in_place.restart = RestartPolicy {
            name: host.restart_policy.name.clone(),
            max_retries: host.restart_policy.maximum_retry_count,
        };
    }
    spec.recreate.cap_add.clone_from(&host.cap_add);
    spec.recreate.cap_drop.clone_from(&host.cap_drop);
    let ports = &mut spec.recreate.ports;
    for (port, bindings) in &host.port_bindings {
        let (container_port, proto) = port_of(port);
        ports.extend(bindings.iter().map(|binding| PortBinding {
            container_port,
            proto: proto.to_owned(),
            host_ip: binding.host_ip.clone(),
            host_port: binding.host_port.clone(),
        }));
    }
    ports.sort_by(|a, b| {
        (a.container_port, &a.proto, &a.host_port).cmp(&(b.container_port, &b.proto, &b.host_port))
    });
    spec.recreate.mounts = edit_rows(host);
}

fn read_networks(spec: &mut EditSpec, inspect: &Inspect) {
    let Some(settings) = &inspect.network_settings else {
        return;
    };
    let name = spec.in_place.name.clone();
    spec.in_place.networks = settings
        .networks
        .iter()
        .map(|(network, endpoint)| {
            let config = endpoint.ipam_config.clone().unwrap_or_default();
            EditNetwork {
                name: network.clone(),
                // The engine adds the short id and the name itself.
                aliases: endpoint
                    .aliases
                    .iter()
                    .filter(|alias| *alias != short_id(&inspect.id) && **alias != name)
                    .cloned()
                    .collect(),
                ipv4: config.ipv4,
                ipv6: config.ipv6,
            }
        })
        .collect();
}

fn read_anonymous(spec: &mut EditSpec, inspect: &Inspect) {
    let mut anonymous: Vec<AnonVolume> = inspect
        .mounts
        .iter()
        .filter(|mount| {
            mount.kind == "volume"
                && !mount.name.is_empty()
                && !spec
                    .recreate
                    .mounts
                    .iter()
                    .any(|row| row.target == mount.destination)
        })
        .map(|mount| AnonVolume {
            name: mount.name.clone(),
            destination: mount.destination.clone(),
        })
        .collect();
    anonymous.sort_by(|a, b| a.destination.cmp(&b.destination));
    spec.anonymous_volumes = anonymous;
}

fn hash(in_place: &InPlaceSpec, recreate: &RecreateSpec) -> String {
    // Plain structs of strings and numbers encode.
    let bytes = serde_json::to_vec(&(in_place, recreate)).unwrap_or_default();
    hex_digest(&bytes)
}

/// Settings a recreate keeps but the editor does not show.
fn preserved(inspect: &Inspect, host: &HostConfig) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |when: bool, text: &dyn Fn() -> String| {
        if when {
            out.push(text());
        }
    };
    let joined = |items: Vec<&str>| items.join(", ");
    add(host.privileged, &|| "privileged".to_owned());
    add(!host.tmpfs.is_empty(), &|| {
        let keys = host.tmpfs.keys().map(String::as_str).collect();
        format!("tmpfs {}", joined(keys))
    });
    add(!host.devices.is_empty(), &|| {
        format!("devices ({})", host.devices.len())
    });
    add(!host.volumes_from.is_empty(), &|| {
        format!("volumes-from {}", host.volumes_from.join(", "))
    });
    let driver = &host.log_config.kind;
    add(!driver.is_empty() && driver != "json-file", &|| {
        format!("log driver {driver}")
    });
    add(!host.links.is_empty(), &|| "links".to_owned());
    let mode = network_mode(&host.network_mode);
    add(mode != "bridge", &|| format!("network mode {mode}"));
    add(host.init == Some(true), &|| "init".to_owned());
    add(!host.ulimits.is_empty(), &|| "ulimits".to_owned());
    add(!host.sysctls.is_empty(), &|| "sysctls".to_owned());
    add(!host.dns.is_empty(), &|| "dns".to_owned());
    add(!host.extra_hosts.is_empty(), &|| "extra hosts".to_owned());
    if let Some(config) = &inspect.config {
        add(config.healthcheck.is_some(), &|| "healthcheck".to_owned());
        add(!config.working_dir.is_empty(), &|| {
            format!("workdir {}", config.working_dir)
        });
        add(!config.stop_signal.is_empty(), &|| {
            format!("stop signal {}", config.stop_signal)
        });
    }
    out
}

/// The names of the containers that use `id`'s network.
pub fn dependents_of(id: &str, name: &str, rows: &[ContainerRow]) -> Vec<String> {
    let mut out: Vec<String> = rows
        .iter()
        .filter(|row| row.id != id)
        .filter(|row| {
            row.host_config
                .network_mode
                .strip_prefix("container:")
                .is_some_and(|other| other == id || other == name || other == short_id(id))
        })
        .map(|row| trim_name(&row.names))
        .collect();
    out.sort();
    out
}
